//! Four canonical pure-Rust differential rendering scenes exercising `ef-render-pathtrace`
//! BVH intersection, energy-conserving hosiery ray bounce, open SVGF reconstruction, and
//! `ef-cloth-hair-sim` hosiery presets.

use ef_cloth_hair_sim::{HosieryOpticalParams, HosieryPreset};
use ef_render_pathtrace::{
    BvhTree, DemodulatedGuideSet, OpenSvgfBackend, Ray, SvgfEdgeParams, Triangle, UpscalerBackend,
    Vec3, compute_svgf_edge_weight, evaluate_hosiery_ray_bounce,
};
use serde::{Deserialize, Serialize};

use crate::DiffRenderError;
use crate::image_buffer::{RgbaF32Frame, RgbaFrame, linear_to_srgb};

const MAX_RENDER_RESOLUTION: u32 = 1024;
const MAT_TABLE: u32 = 1;
const MAT_CARD_FACE: u32 = 2;
const MAT_CARD_BORDER: u32 = 3;
const MAT_LEG: u32 = 4;
const MAT_PEDESTAL: u32 = 5;
const MAT_CRYSTAL: u32 = 6;

/// Canonical optical stress scenes evaluated across rendering tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CanonicalDiffScene {
    /// Foil-treated playing card resting on a lit tabletop with iridescent sheen.
    CardFoilTabletop,
    /// Curved silhouette clad in sheer 15-denier silk hosiery testing Beer-Lambert gradients.
    HosierySheerGradient,
    /// Fine diamond fishnet lattice under varying stretch testing moire suppression.
    FishnetMoireStress,
    /// Emissive summon crystal above an arena pedestal testing HDR bloom and tone mapping.
    BossSummonVfxBloom,
}

impl CanonicalDiffScene {
    /// Ordered list of all four canonical differential test scenes.
    pub const ALL: [Self; 4] = [
        Self::CardFoilTabletop,
        Self::HosierySheerGradient,
        Self::FishnetMoireStress,
        Self::BossSummonVfxBloom,
    ];

    /// Stable filesystem-safe slug for heatmap output naming.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::CardFoilTabletop => "card_foil_tabletop",
            Self::HosierySheerGradient => "hosiery_sheer_gradient",
            Self::FishnetMoireStress => "fishnet_moire_stress",
            Self::BossSummonVfxBloom => "boss_summon_vfx_bloom",
        }
    }

    /// Human-readable display label for reports.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::CardFoilTabletop => "CardFoilTabletop",
            Self::HosierySheerGradient => "HosierySheerGradient",
            Self::FishnetMoireStress => "FishnetMoireStress",
            Self::BossSummonVfxBloom => "BossSummonVfxBloom",
        }
    }
}

/// Rendering quality tier or reference path exercised by [`render_canonical_scene`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RenderMode {
    /// 2x2 stratified supersampled analytical reference baseline.
    SupersampledReference,
    /// Desktop path-traced single-sample tier.
    Tier1PathTrace,
    /// Neural-assisted / open SVGF guide-reconstructed tier.
    Tier3NeuralAssisted,
    /// Mobile / WebGPU reduced-precision fallback tier.
    Tier4MobileWebGpu,
}

impl RenderMode {
    /// Stable lowercase identifier suitable for composite report names.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SupersampledReference => "supersampled_ref",
            Self::Tier1PathTrace => "tier1_pathtrace",
            Self::Tier3NeuralAssisted => "tier3_neural_svgf",
            Self::Tier4MobileWebGpu => "tier4_mobile_webgpu",
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct SampleShading {
    rgb: [f32; 3],
    diffuse_lum: f32,
    specular_lum: f32,
    depth: f32,
    motion_len: f32,
    hosiery_transmittance: f32,
    hosiery_coverage: f32,
}

impl SampleShading {
    fn to_guides(self) -> DemodulatedGuideSet {
        DemodulatedGuideSet {
            diffuse_luminance: self.diffuse_lum.max(0.0),
            specular_luminance: self.specular_lum.max(0.0),
            linear_depth: self.depth.max(0.0),
            motion_vector_len: self.motion_len.max(0.0),
            hosiery_transmittance: self.hosiery_transmittance.clamp(0.0, 1.0),
            hosiery_coverage: self.hosiery_coverage.clamp(0.0, 1.0),
        }
    }
}

/// Render a canonical differential scene at `size x size` resolution for `mode`.
///
/// Setting `perturbation > 0.0` deterministically injects artifact amplitudes
/// (moire/aliasing, firefly HDR spikes, or tint shifts) for negative diff tests.
/// Returns both the tone-mapped sRGB [`RgbaFrame`] and the linear HDR [`RgbaF32Frame`].
pub fn render_canonical_scene(
    scene: CanonicalDiffScene,
    mode: RenderMode,
    size: u32,
    perturbation: f32,
) -> Result<(RgbaFrame, RgbaF32Frame), DiffRenderError> {
    if size == 0 || size > MAX_RENDER_RESOLUTION {
        return Err(DiffRenderError::InvalidResolution(size));
    }
    if !perturbation.is_finite() || perturbation < 0.0 {
        return Err(DiffRenderError::InvalidParameter(
            "perturbation must be finite and non-negative",
        ));
    }

    let ctx = SceneContext::build(scene);
    let side = size as usize;
    let total = side * side;
    let mut base_samples = Vec::with_capacity(total);

    for y in 0..size {
        for x in 0..size {
            let sample = match mode {
                RenderMode::SupersampledReference => {
                    const OFFSETS: [(f32, f32); 4] =
                        [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
                    ctx.trace_multisampled(x, y, size, &OFFSETS)?
                }
                RenderMode::Tier1PathTrace
                | RenderMode::Tier3NeuralAssisted
                | RenderMode::Tier4MobileWebGpu => {
                    // Use 2x2 subpixel edge AA matching the reference footprint so cross-tier
                    // diffs isolate sampling noise, SVGF reconstruction, and mobile quantization.
                    const TIER_OFFSETS: [(f32, f32); 4] =
                        [(0.22, 0.28), (0.78, 0.22), (0.28, 0.78), (0.72, 0.72)];
                    ctx.trace_multisampled(x, y, size, &TIER_OFFSETS)?
                }
            };
            base_samples.push(sample);
        }
    }

    let svgf = OpenSvgfBackend;
    let edge_params = SvgfEdgeParams::default();
    let mut hdr_pixels = Vec::with_capacity(total);
    let mut srgb_pixels = Vec::with_capacity(total);

    for y in 0..side {
        for x in 0..side {
            let idx = y * side + x;
            let sample = base_samples[idx];
            let mut rgb = match mode {
                RenderMode::SupersampledReference => sample.rgb,
                RenderMode::Tier1PathTrace => {
                    let hash = pixel_noise(x as u32, y as u32, 0x17A5);
                    let jitter = (hash - 0.5) * 0.008;
                    [
                        (sample.rgb[0] + jitter).max(0.0),
                        (sample.rgb[1] + jitter * 0.9).max(0.0),
                        (sample.rgb[2] + jitter * 0.8).max(0.0),
                    ]
                }
                RenderMode::Tier3NeuralAssisted => {
                    let center_g = sample.to_guides();
                    let recon = svgf.reconstruct_frame(&center_g);
                    let raw_lum =
                        (center_g.diffuse_luminance + center_g.specular_luminance).max(1.0e-5);
                    let energy_ratio = (recon.combined_luminance / raw_lum).clamp(0.88, 1.04);

                    let mut weight_sum = 1.0_f32;
                    let mut rgb_sum = sample.rgb;
                    for (dx, dy) in [(-1_isize, 0_isize), (1, 0), (0, -1), (0, 1)] {
                        let nx = (x as isize + dx).clamp(0, side as isize - 1) as usize;
                        let ny = (y as isize + dy).clamp(0, side as isize - 1) as usize;
                        let neighbor = base_samples[ny * side + nx];
                        let w = compute_svgf_edge_weight(
                            &edge_params,
                            &center_g,
                            &neighbor.to_guides(),
                        ) * 0.12;
                        weight_sum += w;
                        for (dst, src) in rgb_sum.iter_mut().zip(neighbor.rgb) {
                            *dst += src * w;
                        }
                    }
                    let inv_w = 1.0 / weight_sum;
                    [
                        (rgb_sum[0] * inv_w * energy_ratio).max(0.0),
                        (rgb_sum[1] * inv_w * energy_ratio).max(0.0),
                        (rgb_sum[2] * inv_w * energy_ratio).max(0.0),
                    ]
                }
                RenderMode::Tier4MobileWebGpu => {
                    // Simulate compact mobile half-precision quantization and soft highlight roll-off.
                    let quant = |c: f32| -> f32 {
                        let rolled = c * 0.985;
                        ((rolled * 192.0).round() / 192.0).max(0.0)
                    };
                    [
                        quant(sample.rgb[0]),
                        quant(sample.rgb[1]),
                        quant(sample.rgb[2]),
                    ]
                }
            };

            if perturbation > 0.0 {
                rgb = apply_perturbation(scene, x as u32, y as u32, size, rgb, perturbation);
            }

            hdr_pixels.push([rgb[0], rgb[1], rgb[2], 1.0]);
            let mapped = tonemap_reinhard(rgb);
            srgb_pixels.push([
                linear_to_srgb(mapped[0]),
                linear_to_srgb(mapped[1]),
                linear_to_srgb(mapped[2]),
                255,
            ]);
        }
    }

    Ok((
        RgbaFrame::new(size, size, srgb_pixels)?,
        RgbaF32Frame::new(size, size, hdr_pixels)?,
    ))
}

struct SceneContext {
    scene: CanonicalDiffScene,
    bvh: BvhTree,
    hosiery: HosieryOpticalParams,
}

impl SceneContext {
    fn build(scene: CanonicalDiffScene) -> Self {
        let (triangles, hosiery) = match scene {
            CanonicalDiffScene::CardFoilTabletop => (
                build_card_tabletop_triangles(),
                HosieryPreset::Denier5UltraSheer.optical_params(),
            ),
            CanonicalDiffScene::HosierySheerGradient => (
                build_curved_leg_triangles(),
                HosieryPreset::Denier15SheerSilk.optical_params(),
            ),
            CanonicalDiffScene::FishnetMoireStress => (
                build_curved_leg_triangles(),
                HosieryPreset::FishnetFine.optical_params(),
            ),
            CanonicalDiffScene::BossSummonVfxBloom => (
                build_boss_pedestal_triangles(),
                HosieryPreset::Denier40SemiOpaque.optical_params(),
            ),
        };
        Self {
            scene,
            bvh: BvhTree::build(triangles),
            hosiery,
        }
    }

    fn trace_multisampled(
        &self,
        x: u32,
        y: u32,
        size: u32,
        offsets: &[(f32, f32)],
    ) -> Result<SampleShading, DiffRenderError> {
        let mut accum_rgb = [0.0_f32; 3];
        let mut accum_diff = 0.0_f32;
        let mut accum_spec = 0.0_f32;
        let mut accum_depth = 0.0_f32;
        let mut accum_motion = 0.0_f32;
        let mut accum_t = 0.0_f32;
        let mut accum_cov = 0.0_f32;
        for &(ox, oy) in offsets {
            let u = (x as f32 + ox) / size as f32;
            let v = (y as f32 + oy) / size as f32;
            let s = self.trace_pixel(u, v)?;
            for (dst, src) in accum_rgb.iter_mut().zip(s.rgb) {
                *dst += src;
            }
            accum_diff += s.diffuse_lum;
            accum_spec += s.specular_lum;
            accum_depth += s.depth;
            accum_motion += s.motion_len;
            accum_t += s.hosiery_transmittance;
            accum_cov += s.hosiery_coverage;
        }
        let inv = 1.0 / offsets.len() as f32;
        Ok(SampleShading {
            rgb: [accum_rgb[0] * inv, accum_rgb[1] * inv, accum_rgb[2] * inv],
            diffuse_lum: accum_diff * inv,
            specular_lum: accum_spec * inv,
            depth: accum_depth * inv,
            motion_len: accum_motion * inv,
            hosiery_transmittance: accum_t * inv,
            hosiery_coverage: accum_cov * inv,
        })
    }

    fn trace_pixel(&self, u: f32, v: f32) -> Result<SampleShading, DiffRenderError> {
        let nx = u * 2.0 - 1.0;
        let ny = 1.0 - v * 2.0;
        let ray = Ray::new(
            Vec3::new(0.0, 0.25, 2.2),
            Vec3::new(nx * 0.65, ny * 0.65 - 0.08, -1.0).normalize(),
            0.01,
            20.0,
        );

        match self.scene {
            CanonicalDiffScene::CardFoilTabletop => Ok(self.shade_card_tabletop(&ray, u, v)),
            CanonicalDiffScene::HosierySheerGradient => self.shade_hosiery_scene(&ray, u, v, false),
            CanonicalDiffScene::FishnetMoireStress => self.shade_hosiery_scene(&ray, u, v, true),
            CanonicalDiffScene::BossSummonVfxBloom => Ok(self.shade_boss_summon(&ray, u, v)),
        }
    }

    fn shade_card_tabletop(&self, ray: &Ray, u: f32, v: f32) -> SampleShading {
        let light_dir = Vec3::new(0.45, 0.72, 0.52).normalize();
        let view_dir = ray.dir.scale(-1.0).normalize();
        let Some(hit) = self.bvh.intersect_ray(ray) else {
            let sky = 0.06 + 0.14 * (1.0 - v);
            return SampleShading {
                rgb: [sky * 0.7, sky * 0.85, sky * 1.2],
                diffuse_lum: sky,
                specular_lum: 0.0,
                depth: 12.0,
                motion_len: 0.0,
                hosiery_transmittance: 1.0,
                hosiery_coverage: 0.0,
            };
        };

        let ndotl = hit.normal.dot(light_dir).max(0.0);
        let half_vec = (light_dir + view_dir).normalize();
        let spec = hit.normal.dot(half_vec).max(0.0).powf(24.0);

        let (rgb, spec_boost) = match hit.material_id {
            MAT_CARD_FACE => {
                let diag = (hit.point.x * 2.2 + hit.point.y * 1.7 + 0.35).sin() * 0.5 + 0.5;
                let foil = [
                    0.35 + 0.65 * diag,
                    0.48 + 0.42 * (1.0 - diag),
                    0.85 + 0.25 * (diag * std::f32::consts::PI).sin(),
                ];
                let base = [0.24, 0.32, 0.58];
                let s = spec * 1.35;
                (
                    [
                        base[0] * (0.28 + 0.72 * ndotl) + foil[0] * s * 0.65,
                        base[1] * (0.28 + 0.72 * ndotl) + foil[1] * s * 0.65,
                        base[2] * (0.28 + 0.72 * ndotl) + foil[2] * s * 0.65,
                    ],
                    s,
                )
            }
            MAT_CARD_BORDER => (
                [
                    0.78 * (0.35 + 0.65 * ndotl) + spec * 0.55,
                    0.62 * (0.35 + 0.65 * ndotl) + spec * 0.45,
                    0.26 * (0.35 + 0.65 * ndotl) + spec * 0.20,
                ],
                spec * 0.5,
            ),
            _ => {
                let wood = 0.88 + 0.12 * ((hit.point.x * 4.5).sin() * (hit.point.z * 3.0).cos());
                let tint = if hit.material_id == MAT_TABLE {
                    [0.24 * wood, 0.18 * wood, 0.15 * wood]
                } else {
                    [0.18, 0.18, 0.22]
                };
                (
                    [
                        tint[0] * (0.30 + 0.70 * ndotl) + spec * 0.12,
                        tint[1] * (0.30 + 0.70 * ndotl) + spec * 0.12,
                        tint[2] * (0.30 + 0.70 * ndotl) + spec * 0.15,
                    ],
                    spec * 0.12,
                )
            }
        };

        let diffuse_lum = (rgb[0] + rgb[1] + rgb[2]) / 3.0;
        let _ = u;
        SampleShading {
            rgb,
            diffuse_lum,
            specular_lum: spec_boost,
            depth: hit.t,
            motion_len: 0.2,
            hosiery_transmittance: 1.0,
            hosiery_coverage: 0.0,
        }
    }

    fn shade_hosiery_scene(
        &self,
        ray: &Ray,
        u: f32,
        v: f32,
        is_fishnet: bool,
    ) -> Result<SampleShading, DiffRenderError> {
        let light_dir = Vec3::new(-0.35, 0.55, 0.76).normalize();
        let view_dir = ray.dir.scale(-1.0).normalize();
        let Some(hit) = self.bvh.intersect_ray(ray) else {
            let bg = 0.08 + 0.16 * v;
            return Ok(SampleShading {
                rgb: [bg * 0.85, bg * 0.82, bg * 1.15],
                diffuse_lum: bg,
                specular_lum: 0.0,
                depth: 10.0,
                motion_len: 0.0,
                hosiery_transmittance: 1.0,
                hosiery_coverage: 0.0,
            });
        };

        let ndotv = hit.normal.dot(view_dir).clamp(0.05, 1.0);
        let ndotl = hit.normal.dot(light_dir).max(0.0);
        let stretch_u = 1.05 + 0.45 * (1.0 - v);
        let stretch_v = 1.02 + 0.22 * (u - 0.5).abs();
        let uv_mm = if is_fishnet {
            // Macro framing (~3 diamond repeats across viewport) above the 32x32 Nyquist limit.
            [u * 16.0, v * 16.0]
        } else {
            [hit.point.x * 16.0, hit.point.y * 16.0]
        };
        let bounce =
            evaluate_hosiery_ray_bounce(&self.hosiery, stretch_u, stretch_v, ndotv, uv_mm)?;

        let skin_base = [0.88, 0.68, 0.56];
        let dye = if is_fishnet {
            [0.06, 0.05, 0.08]
        } else {
            [0.14, 0.11, 0.16]
        };
        let rim = (1.0 - ndotv).powf(2.2) * bounce.reflectance * 1.6;
        let diffuse = 0.28 + 0.72 * ndotl;

        let mut rgb = [0.0_f32; 3];
        for (c, out) in rgb.iter_mut().enumerate() {
            let lit_skin = skin_base[c] * diffuse * bounce.transmittance;
            let fiber = dye[c] * diffuse * (1.0 - bounce.transmittance);
            *out = (lit_skin + fiber + rim * (0.85 + 0.15 * c as f32)).max(0.0);
        }

        let diffuse_lum = (rgb[0] + rgb[1] + rgb[2]) / 3.0;
        let _ = MAT_LEG;
        Ok(SampleShading {
            rgb,
            diffuse_lum,
            specular_lum: rim,
            depth: hit.t,
            motion_len: if is_fishnet { 0.35 } else { 0.15 },
            hosiery_transmittance: bounce.transmittance,
            hosiery_coverage: bounce.fishnet_coverage,
        })
    }

    fn shade_boss_summon(&self, ray: &Ray, u: f32, v: f32) -> SampleShading {
        let light_dir = Vec3::new(0.25, 0.85, 0.45).normalize();
        let view_dir = ray.dir.scale(-1.0).normalize();
        let dx = u - 0.5;
        let dy = v - 0.42;
        let radial = (dx * dx + dy * dy).sqrt();
        let ring = (-((radial - 0.31) * 18.0).powi(2)).exp();
        let halo = (-radial * 4.5).exp();

        let (mut rgb, depth, spec_lum) = if let Some(hit) = self.bvh.intersect_ray(ray) {
            let ndotl = hit.normal.dot(light_dir).max(0.0);
            let half_vec = (light_dir + view_dir).normalize();
            let spec = hit.normal.dot(half_vec).max(0.0).powf(20.0);
            if hit.material_id == MAT_CRYSTAL {
                // Deliberately HDR (> 1.0) core to exercise HDR finiteness and tone mapping.
                let core = [
                    0.95 * (0.55 + 0.45 * ndotl) + 1.35 * spec + 0.90 * halo,
                    0.42 * (0.55 + 0.45 * ndotl) + 0.95 * spec + 0.45 * halo,
                    1.65 * (0.55 + 0.45 * ndotl) + 1.85 * spec + 1.15 * halo,
                ];
                (core, hit.t, spec * 1.4)
            } else {
                let stone = [
                    0.16 * (0.28 + 0.72 * ndotl) + 0.30 * halo,
                    0.15 * (0.28 + 0.72 * ndotl) + 0.18 * halo,
                    0.24 * (0.28 + 0.72 * ndotl) + 0.46 * halo,
                ];
                (stone, hit.t, spec * 0.25)
            }
        } else {
            let backdrop = [
                0.05 + 0.12 * (1.0 - v),
                0.04 + 0.08 * (1.0 - v),
                0.11 + 0.18 * (1.0 - v),
            ];
            (backdrop, 14.0, 0.0)
        };

        rgb[0] += ring * 1.25 + halo * 0.35;
        rgb[1] += ring * 0.65 + halo * 0.18;
        rgb[2] += ring * 1.85 + halo * 0.60;

        let diffuse_lum = (rgb[0] + rgb[1] + rgb[2]) / 3.0;
        let _ = MAT_PEDESTAL;
        SampleShading {
            rgb,
            diffuse_lum,
            specular_lum: spec_lum + ring * 0.6,
            depth,
            motion_len: 0.4,
            hosiery_transmittance: 1.0,
            hosiery_coverage: 0.0,
        }
    }
}

fn build_card_tabletop_triangles() -> Vec<Triangle> {
    vec![
        // Tabletop plane.
        Triangle::new(
            Vec3::new(-2.4, -0.55, -2.0),
            Vec3::new(2.4, -0.55, -2.0),
            Vec3::new(2.4, -0.55, 1.8),
            MAT_TABLE,
        ),
        Triangle::new(
            Vec3::new(-2.4, -0.55, -2.0),
            Vec3::new(2.4, -0.55, 1.8),
            Vec3::new(-2.4, -0.55, 1.8),
            MAT_TABLE,
        ),
        // Raised gold card border.
        Triangle::new(
            Vec3::new(-0.62, -0.48, -0.82),
            Vec3::new(0.62, -0.48, -0.82),
            Vec3::new(0.62, 0.66, -0.35),
            MAT_CARD_BORDER,
        ),
        Triangle::new(
            Vec3::new(-0.62, -0.48, -0.82),
            Vec3::new(0.62, 0.66, -0.35),
            Vec3::new(-0.62, 0.66, -0.35),
            MAT_CARD_BORDER,
        ),
        // Inner foil card face sitting slightly in front of border.
        Triangle::new(
            Vec3::new(-0.52, -0.38, -0.78),
            Vec3::new(0.52, -0.38, -0.78),
            Vec3::new(0.52, 0.56, -0.31),
            MAT_CARD_FACE,
        ),
        Triangle::new(
            Vec3::new(-0.52, -0.38, -0.78),
            Vec3::new(0.52, 0.56, -0.31),
            Vec3::new(-0.52, 0.56, -0.31),
            MAT_CARD_FACE,
        ),
    ]
}

fn build_curved_leg_triangles() -> Vec<Triangle> {
    let segments = 12_usize;
    let radius = 0.62_f32;
    let y_bot = -1.15_f32;
    let y_top = 1.25_f32;
    let mut tris = Vec::with_capacity(segments * 2);

    for i in 0..segments {
        let a0 = -1.35 + (2.70 * i as f32) / segments as f32;
        let a1 = -1.35 + (2.70 * (i + 1) as f32) / segments as f32;
        let p00 = Vec3::new(radius * a0.sin(), y_bot, radius * a0.cos() - 0.6);
        let p10 = Vec3::new(radius * a1.sin(), y_bot, radius * a1.cos() - 0.6);
        let p11 = Vec3::new(
            radius * 0.92 * a1.sin(),
            y_top,
            radius * 0.92 * a1.cos() - 0.6,
        );
        let p01 = Vec3::new(
            radius * 0.92 * a0.sin(),
            y_top,
            radius * 0.92 * a0.cos() - 0.6,
        );
        tris.push(Triangle::new(p00, p10, p11, MAT_LEG));
        tris.push(Triangle::new(p00, p11, p01, MAT_LEG));
    }
    tris
}

fn build_boss_pedestal_triangles() -> Vec<Triangle> {
    let apex_top = Vec3::new(0.0, 0.78, -0.35);
    let apex_bot = Vec3::new(0.0, -0.25, -0.35);
    let ring = [
        Vec3::new(0.45, 0.25, -0.35),
        Vec3::new(0.0, 0.25, 0.10),
        Vec3::new(-0.45, 0.25, -0.35),
        Vec3::new(0.0, 0.25, -0.80),
    ];
    let mut tris = vec![
        // Arena pedestal.
        Triangle::new(
            Vec3::new(-2.2, -0.58, -2.0),
            Vec3::new(2.2, -0.58, -2.0),
            Vec3::new(2.2, -0.58, 1.5),
            MAT_PEDESTAL,
        ),
        Triangle::new(
            Vec3::new(-2.2, -0.58, -2.0),
            Vec3::new(2.2, -0.58, 1.5),
            Vec3::new(-2.2, -0.58, 1.5),
            MAT_PEDESTAL,
        ),
    ];
    for i in 0..4 {
        let next = (i + 1) % 4;
        tris.push(Triangle::new(ring[i], ring[next], apex_top, MAT_CRYSTAL));
        tris.push(Triangle::new(ring[next], ring[i], apex_bot, MAT_CRYSTAL));
    }
    tris
}

fn apply_perturbation(
    scene: CanonicalDiffScene,
    x: u32,
    y: u32,
    size: u32,
    mut rgb: [f32; 3],
    amp: f32,
) -> [f32; 3] {
    match scene {
        CanonicalDiffScene::FishnetMoireStress => {
            let checker = if ((x + y) & 1) == 0 { 1.0 } else { -1.0 };
            let delta = checker * amp * 0.55;
            rgb[0] = (rgb[0] + delta).max(0.0);
            rgb[1] = (rgb[1] - delta * 0.7).max(0.0);
            rgb[2] = (rgb[2] + delta * 0.9).max(0.0);
        }
        CanonicalDiffScene::BossSummonVfxBloom => {
            if x == size / 2 && y == size / 2 {
                rgb[0] += amp * 60.0;
                rgb[1] += amp * 55.0;
                rgb[2] += amp * 75.0;
            } else {
                rgb[2] = (rgb[2] + amp * 0.35).max(0.0);
            }
        }
        CanonicalDiffScene::HosierySheerGradient => {
            let stripe = ((y as f32 * 0.9).sin()) * amp * 0.45;
            rgb[0] = (rgb[0] + stripe).max(0.0);
            rgb[1] = (rgb[1] - stripe * 0.4).max(0.0);
            rgb[2] = (rgb[2] + stripe * 0.6).max(0.0);
        }
        CanonicalDiffScene::CardFoilTabletop => {
            rgb[0] = (rgb[0] + amp * 0.45).max(0.0);
            rgb[1] = (rgb[1] - amp * 0.25).max(0.0);
            rgb[2] = (rgb[2] + amp * 0.35).max(0.0);
        }
    }
    rgb
}

#[inline]
fn tonemap_reinhard(rgb: [f32; 3]) -> [f32; 3] {
    let map = |c: f32| -> f32 {
        if !c.is_finite() {
            if c.is_nan() {
                0.0
            } else if c.is_sign_positive() {
                1.0
            } else {
                0.0
            }
        } else {
            let v = c.max(0.0);
            (v / (1.0 + v)).clamp(0.0, 1.0)
        }
    };
    [map(rgb[0]), map(rgb[1]), map(rgb[2])]
}

#[inline]
fn pixel_noise(x: u32, y: u32, seed: u32) -> f32 {
    let mut n = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n as f32) / (u32::MAX as f32)
}
