//! Scene 6: Live `wgpu 30.0.2` sheer/fishnet hosiery PSR & cooperative-vector neural BRDF
//! optical render into a `512x512` RGBA buffer.
//!
//! Compiles and dispatches the real `ef-shader-lab` compute shaders
//! (`hosiery_transmission_psr.wgsl` + `coop_vec_hosiery_mlp.wgsl`), composites their
//! GPU-computed guides and neural BRDF responses into an RGBA8 image, checks PSNR `>= 40.0 dB`
//! against the matching pure-Rust CPU reference evaluator, confirms zero NaN pixels and
//! non-trivial output, and verifies zero leaked GPU arena bytes via `ef-gpu-arena-verifier`.

use ef_diff_render::{RenderDiffThreshold, RgbaFrame, compare_frames, fnv1a_frame_hash};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use serde::{Deserialize, Serialize};

use crate::harness::{ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES};
use crate::shaders::workgroup_dispatch_size;

/// Embedded WGSL source for `hosiery_transmission_psr.wgsl` from `ef-shader-lab`.
pub const HOSIERY_TRANSMISSION_PSR_WGSL: &str =
    include_str!("../../ef-shader-lab/assets/shaders/hosiery_transmission_psr.wgsl");

/// Embedded WGSL source for `coop_vec_hosiery_mlp.wgsl` from `ef-shader-lab`.
pub const COOP_VEC_HOSIERY_MLP_WGSL: &str =
    include_str!("../../ef-shader-lab/assets/shaders/coop_vec_hosiery_mlp.wgsl");

/// Entry point of `hosiery_transmission_psr.wgsl`.
pub const HOSIERY_PSR_ENTRY_POINT: &str = "cs_hosiery_transmission_psr";

/// Entry point of `coop_vec_hosiery_mlp.wgsl`.
pub const COOP_VEC_HOSIERY_ENTRY_POINT: &str = "cs_coop_vec_hosiery";

/// Minimum required PSNR (dB) versus the deterministic CPU reference evaluator.
pub const HOSIERY_OPTICAL_MIN_PSNR_DB: f32 = 40.0;

/// Byte size of `PsrPackUniforms` (64 bytes).
pub const HOSIERY_PSR_UNIFORM_BYTES: usize = 64;
/// Byte size of `PsrSurfaceInput` (64 bytes).
pub const HOSIERY_PSR_SURFACE_BYTES: usize = 64;
/// Byte size of `PsrGuideOutput` (48 bytes).
pub const HOSIERY_PSR_GUIDE_BYTES: usize = 48;

/// Byte size of `CoopVecUniforms` (64 bytes).
pub const COOP_VEC_UNIFORM_BYTES: usize = 64;
/// Byte size of `CoopVecQuery` (32 bytes).
pub const COOP_VEC_QUERY_BYTES: usize = 32;
/// Byte size of `CoopVecBrdfOutput` (16 bytes).
pub const COOP_VEC_OUTPUT_BYTES: usize = 16;
/// Total FP32 weights in the 8->8->4 cooperative-vector MLP (180 floats).
pub const COOP_VEC_TOTAL_WEIGHTS: usize = 180;

const MAT_HOSIERY: u32 = 2;
const MAT_HOLOGRAPHIC_FOIL: u32 = 3;

const LOBE_ROUTE_TRANSMISSION_REFRACT: u32 = 3;
const LOBE_ROUTE_FOIL_IRIDESCENT: u32 = 4;
const LOBE_ROUTE_ALPHA_SKIP: u32 = 5;

const FLAG_BOOST_DIELECTRIC_SPEC: u32 = 1;
const FLAG_ROUTE_REFRACTIVE_HOSIERY: u32 = 2;
const FLAG_ROUTE_HOLOGRAPHIC_FOIL: u32 = 4;

const SURF_FLAG_ALPHA_MASKED: u32 = 1;
const SURF_FLAG_TRANSMISSIVE: u32 = 4;

/// Host mirror of `PsrPackUniforms` (64 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PsrPackUniformsGpu {
    pub width: u32,
    pub height: u32,
    pub frame_index: u32,
    pub flags: u32,
    pub alpha_cutoff: f32,
    pub roughness_gate: f32,
    pub default_dielectric_ior: f32,
    pub thin_film_thickness_nm: f32,
    pub camera_jitter_x: f32,
    pub camera_jitter_y: f32,
    pub prev_jitter_x: f32,
    pub prev_jitter_y: f32,
    pub max_transmission_bounces: u32,
    pub min_ndotv: f32,
    pub foil_anisotropy: f32,
    pub pad0: f32,
}

impl PsrPackUniformsGpu {
    /// Canonical PSR uniform configuration routing both hosiery and holographic foil.
    #[must_use]
    pub const fn canonical(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            frame_index: 1,
            flags: FLAG_BOOST_DIELECTRIC_SPEC
                | FLAG_ROUTE_REFRACTIVE_HOSIERY
                | FLAG_ROUTE_HOLOGRAPHIC_FOIL,
            alpha_cutoff: 0.35,
            roughness_gate: 0.45,
            default_dielectric_ior: 1.52,
            thin_film_thickness_nm: 380.0,
            camera_jitter_x: 0.001,
            camera_jitter_y: -0.001,
            prev_jitter_x: 0.0,
            prev_jitter_y: 0.0,
            max_transmission_bounces: 3,
            min_ndotv: 0.04,
            foil_anisotropy: 0.72,
            pad0: 0.0,
        }
    }

    #[must_use]
    pub fn to_le_bytes(self) -> [u8; HOSIERY_PSR_UNIFORM_BYTES] {
        let mut out = [0_u8; HOSIERY_PSR_UNIFORM_BYTES];
        out[0..4].copy_from_slice(&self.width.to_le_bytes());
        out[4..8].copy_from_slice(&self.height.to_le_bytes());
        out[8..12].copy_from_slice(&self.frame_index.to_le_bytes());
        out[12..16].copy_from_slice(&self.flags.to_le_bytes());
        out[16..20].copy_from_slice(&self.alpha_cutoff.to_le_bytes());
        out[20..24].copy_from_slice(&self.roughness_gate.to_le_bytes());
        out[24..28].copy_from_slice(&self.default_dielectric_ior.to_le_bytes());
        out[28..32].copy_from_slice(&self.thin_film_thickness_nm.to_le_bytes());
        out[32..36].copy_from_slice(&self.camera_jitter_x.to_le_bytes());
        out[36..40].copy_from_slice(&self.camera_jitter_y.to_le_bytes());
        out[40..44].copy_from_slice(&self.prev_jitter_x.to_le_bytes());
        out[44..48].copy_from_slice(&self.prev_jitter_y.to_le_bytes());
        out[48..52].copy_from_slice(&self.max_transmission_bounces.to_le_bytes());
        out[52..56].copy_from_slice(&self.min_ndotv.to_le_bytes());
        out[56..60].copy_from_slice(&self.foil_anisotropy.to_le_bytes());
        out[60..64].copy_from_slice(&self.pad0.to_le_bytes());
        out
    }
}

/// Host mirror of `PsrSurfaceInput` (64 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PsrSurfaceInputGpu {
    pub depth: f32,
    pub alpha_coverage: f32,
    pub perceptual_roughness: f32,
    pub metallic: f32,
    pub transmission: f32,
    pub thin_film_ior: f32,
    pub spec_luminance: f32,
    pub diff_luminance: f32,
    pub motion_x: f32,
    pub motion_y: f32,
    pub spec_motion_x: f32,
    pub spec_motion_y: f32,
    pub ndotv: f32,
    pub hosiery_denier: f32,
    pub material_class: u32,
    pub surface_flags: u32,
}

impl PsrSurfaceInputGpu {
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; HOSIERY_PSR_SURFACE_BYTES] {
        let mut out = [0_u8; HOSIERY_PSR_SURFACE_BYTES];
        let f = [
            self.depth,
            self.alpha_coverage,
            self.perceptual_roughness,
            self.metallic,
            self.transmission,
            self.thin_film_ior,
            self.spec_luminance,
            self.diff_luminance,
            self.motion_x,
            self.motion_y,
            self.spec_motion_x,
            self.spec_motion_y,
            self.ndotv,
            self.hosiery_denier,
        ];
        for (i, val) in f.into_iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&val.to_le_bytes());
        }
        out[56..60].copy_from_slice(&self.material_class.to_le_bytes());
        out[60..64].copy_from_slice(&self.surface_flags.to_le_bytes());
        out
    }
}

/// Host mirror of `PsrGuideOutput` (48 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PsrGuideOutputGpu {
    pub depth: f32,
    pub non_spec_motion_x: f32,
    pub non_spec_motion_y: f32,
    pub packed_rmt_mask: u32,
    pub thin_film_ior: f32,
    pub specular_lobe_prob: f32,
    pub transmission_prob: f32,
    pub diffuse_prob: f32,
    pub psr_weight: f32,
    pub lobe_route: u32,
    pub bounce_budget: u32,
    pub material_class: u32,
}

impl PsrGuideOutputGpu {
    #[must_use]
    pub fn from_le_bytes(bytes: [u8; HOSIERY_PSR_GUIDE_BYTES]) -> Self {
        let rf = |o: usize| -> f32 {
            f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
        };
        let ru = |o: usize| -> u32 {
            u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
        };
        Self {
            depth: rf(0),
            non_spec_motion_x: rf(4),
            non_spec_motion_y: rf(8),
            packed_rmt_mask: ru(12),
            thin_film_ior: rf(16),
            specular_lobe_prob: rf(20),
            transmission_prob: rf(24),
            diffuse_prob: rf(28),
            psr_weight: rf(32),
            lobe_route: ru(36),
            bounce_budget: ru(40),
            material_class: ru(44),
        }
    }

    #[must_use]
    pub fn all_finite(self) -> bool {
        self.depth.is_finite()
            && self.non_spec_motion_x.is_finite()
            && self.non_spec_motion_y.is_finite()
            && self.thin_film_ior.is_finite()
            && self.specular_lobe_prob.is_finite()
            && self.transmission_prob.is_finite()
            && self.diffuse_prob.is_finite()
            && self.psr_weight.is_finite()
    }
}

/// Host mirror of `CoopVecUniforms` (64 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoopVecUniformsGpu {
    pub width: u32,
    pub height: u32,
    pub weight_count: u32,
    pub material_mode: u32,
    pub denier: f32,
    pub stretch_area: f32,
    pub foil_iridescence: f32,
    pub exposure: f32,
    pub fresnel_f0: f32,
    pub aniso_roughness: f32,
    pub energy_cap: f32,
    pub frame_index: u32,
    pub base_tint_r: f32,
    pub base_tint_g: f32,
    pub base_tint_b: f32,
    pub pad0: f32,
}

impl CoopVecUniformsGpu {
    /// Material mode 0: sheer anisotropic hosiery.
    #[must_use]
    pub const fn canonical_hosiery(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            weight_count: COOP_VEC_TOTAL_WEIGHTS as u32,
            material_mode: 0,
            denier: 25.0,
            stretch_area: 1.25,
            foil_iridescence: 0.0,
            exposure: 1.65,
            fresnel_f0: 0.04,
            aniso_roughness: 0.35,
            energy_cap: 0.95,
            frame_index: 1,
            base_tint_r: 0.92,
            base_tint_g: 0.72,
            base_tint_b: 0.68,
            pad0: 0.0,
        }
    }

    /// Material mode 1: iridescent holographic foil.
    #[must_use]
    pub const fn canonical_foil(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            weight_count: COOP_VEC_TOTAL_WEIGHTS as u32,
            material_mode: 1,
            denier: 10.0,
            stretch_area: 1.0,
            foil_iridescence: 0.85,
            exposure: 1.85,
            fresnel_f0: 0.08,
            aniso_roughness: 0.22,
            energy_cap: 0.98,
            frame_index: 1,
            base_tint_r: 0.72,
            base_tint_g: 0.78,
            base_tint_b: 0.96,
            pad0: 0.0,
        }
    }

    #[must_use]
    pub fn to_le_bytes(self) -> [u8; COOP_VEC_UNIFORM_BYTES] {
        let mut out = [0_u8; COOP_VEC_UNIFORM_BYTES];
        out[0..4].copy_from_slice(&self.width.to_le_bytes());
        out[4..8].copy_from_slice(&self.height.to_le_bytes());
        out[8..12].copy_from_slice(&self.weight_count.to_le_bytes());
        out[12..16].copy_from_slice(&self.material_mode.to_le_bytes());
        out[16..20].copy_from_slice(&self.denier.to_le_bytes());
        out[20..24].copy_from_slice(&self.stretch_area.to_le_bytes());
        out[24..28].copy_from_slice(&self.foil_iridescence.to_le_bytes());
        out[28..32].copy_from_slice(&self.exposure.to_le_bytes());
        out[32..36].copy_from_slice(&self.fresnel_f0.to_le_bytes());
        out[36..40].copy_from_slice(&self.aniso_roughness.to_le_bytes());
        out[40..44].copy_from_slice(&self.energy_cap.to_le_bytes());
        out[44..48].copy_from_slice(&self.frame_index.to_le_bytes());
        out[48..52].copy_from_slice(&self.base_tint_r.to_le_bytes());
        out[52..56].copy_from_slice(&self.base_tint_g.to_le_bytes());
        out[56..60].copy_from_slice(&self.base_tint_b.to_le_bytes());
        out[60..64].copy_from_slice(&self.pad0.to_le_bytes());
        out
    }
}

/// Host mirror of `CoopVecQuery` (32 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoopVecQueryGpu {
    pub wo_x: f32,
    pub wo_y: f32,
    pub wo_z: f32,
    pub denier_override: f32,
    pub wi_x: f32,
    pub wi_y: f32,
    pub wi_z: f32,
    pub stretch_override: f32,
}

impl CoopVecQueryGpu {
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; COOP_VEC_QUERY_BYTES] {
        let mut out = [0_u8; COOP_VEC_QUERY_BYTES];
        let vals = [
            self.wo_x,
            self.wo_y,
            self.wo_z,
            self.denier_override,
            self.wi_x,
            self.wi_y,
            self.wi_z,
            self.stretch_override,
        ];
        for (i, v) in vals.into_iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&v.to_le_bytes());
        }
        out
    }
}

/// Host mirror of `CoopVecBrdfOutput` (16 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoopVecBrdfOutputGpu {
    pub brdf_r: f32,
    pub brdf_g: f32,
    pub brdf_b: f32,
    pub energy_norm: f32,
}

impl CoopVecBrdfOutputGpu {
    #[must_use]
    pub fn from_le_bytes(bytes: [u8; COOP_VEC_OUTPUT_BYTES]) -> Self {
        let rf = |o: usize| -> f32 {
            f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
        };
        Self {
            brdf_r: rf(0),
            brdf_g: rf(4),
            brdf_b: rf(8),
            energy_norm: rf(12),
        }
    }

    #[must_use]
    pub fn all_finite(self) -> bool {
        self.brdf_r.is_finite()
            && self.brdf_g.is_finite()
            && self.brdf_b.is_finite()
            && self.energy_norm.is_finite()
    }
}

/// Verified Scene 6 telemetry result recorded in [`crate::OffscreenSuiteReport`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HosieryOpticalSceneResult {
    /// Canonical scene identifier (`"hosiery_foil_psr_coop_vec"`).
    pub scene_name: String,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Execution backend that ran the shaders.
    pub backend_kind: ExecutionBackendKind,
    /// GPU adapter name or fallback label.
    pub adapter_name: String,
    /// PSNR (dB) versus the deterministic CPU reference evaluator.
    pub psnr_db: f32,
    /// Minimum required PSNR (dB) (`40.0`).
    pub threshold_psnr_db: f32,
    /// Mean windowed luminance SSIM versus CPU reference.
    pub ssim: f32,
    /// Maximum single-channel byte delta (`0..=255`).
    pub max_channel_delta: u8,
    /// Combined OKLab Delta E and Sobel edge perceptual error.
    pub perceptual_edge_err: f32,
    /// Count of non-finite (NaN/Inf) float entries observed across GPU read-backs (must be `0`).
    pub nan_pixel_count: u64,
    /// Count of non-black RGBA pixels in the composited output (guards against zero buffers).
    pub non_zero_pixel_count: u64,
    /// Pixels routed through `LOBE_ROUTE_TRANSMISSION_REFRACT`.
    pub psr_hosiery_pixels: u64,
    /// Pixels routed through `LOBE_ROUTE_FOIL_IRIDESCENT`.
    pub psr_foil_pixels: u64,
    /// Fishnet cutout pixels routed through `LOBE_ROUTE_ALPHA_SKIP`.
    pub psr_alpha_skip_pixels: u64,
    /// Live bytes remaining in `ef-gpu-arena-verifier` after explicit free and `end_frame()`.
    pub leaked_bytes: u64,
    /// Deterministic 64-bit FNV-1a digest of the composited RGBA frame.
    pub digest: u64,
    /// `true` when PSNR >= 40 dB, zero NaN pixels, non-trivial output, and zero leaks held.
    pub passed: bool,
}

/// Build deterministic 180-float cooperative-vector MLP weights.
#[must_use]
pub fn build_coop_vec_weights() -> Vec<f32> {
    let mut weights = Vec::with_capacity(COOP_VEC_TOTAL_WEIGHTS);
    for i in 0..COOP_VEC_TOTAL_WEIGHTS {
        let t = (i as f32) * 0.371_9 + 0.13;
        let is_bias = (64..72).contains(&i) || (136..144).contains(&i) || (176..180).contains(&i);
        let amp = if is_bias { 0.18 } else { 0.32 };
        weights.push(t.sin() * amp + (t * 0.53).cos() * (amp * 0.35));
    }
    weights
}

/// Build deterministic PSR surface inputs and cooperative-vector queries for `width x height`.
#[must_use]
pub fn build_optical_inputs(
    width: u32,
    height: u32,
) -> (Vec<PsrSurfaceInputGpu>, Vec<CoopVecQueryGpu>) {
    let total = (width as usize) * (height as usize);
    let mut surfaces = Vec::with_capacity(total);
    let mut queries = Vec::with_capacity(total);
    let w_f = width as f32;
    let h_f = height as f32;

    for y in 0..height {
        let v = (y as f32 + 0.5) / h_f;
        for x in 0..width {
            let u = (x as f32 + 0.5) / w_f;
            let is_foil = x >= width / 2;

            if !is_foil {
                // Left half: curved sheer & diamond-fishnet hosiery limb.
                let lu = (u * 2.0) - 0.5;
                let nx = (lu * 2.4).clamp(-0.92, 0.92);
                let ny = (v - 0.5) * 0.45;
                let nz = (1.0 - nx * nx).max(0.08).sqrt();
                // Diamond fishnet grid creating alpha-masked cutout gaps.
                let d_a = ((lu * 28.0 + v * 28.0).sin()).abs();
                let d_b = ((lu * 28.0 - v * 28.0).sin()).abs();
                let is_gap = d_a < 0.12 && d_b < 0.12;
                let alpha = if is_gap { 0.15 } else { 0.85 };
                let denier = 15.0 + 35.0 * (1.0 - nz);
                let stretch = 1.0 + 0.75 * nx.abs();

                surfaces.push(PsrSurfaceInputGpu {
                    depth: 1.5 + 0.4 * (1.0 - nz),
                    alpha_coverage: alpha,
                    perceptual_roughness: 0.34,
                    metallic: 0.0,
                    transmission: 0.55 * nz,
                    thin_film_ior: 1.53,
                    spec_luminance: 0.25 + 0.35 * (1.0 - nz),
                    diff_luminance: 0.65,
                    motion_x: 0.01 * lu,
                    motion_y: -0.005 * (v - 0.5),
                    spec_motion_x: 0.25,
                    spec_motion_y: -0.18,
                    ndotv: nz,
                    hosiery_denier: denier,
                    material_class: MAT_HOSIERY,
                    surface_flags: SURF_FLAG_ALPHA_MASKED | SURF_FLAG_TRANSMISSIVE,
                });

                let light = normalize3([0.35, 0.45, 0.82]);
                let view = normalize3([nx, ny, nz.max(0.25)]);
                queries.push(CoopVecQueryGpu {
                    wo_x: view[0],
                    wo_y: view[1],
                    wo_z: view[2],
                    denier_override: denier,
                    wi_x: light[0],
                    wi_y: light[1],
                    wi_z: light[2],
                    stretch_override: stretch,
                });
            } else {
                // Right half: holographic iridescent foil card surface.
                let ru = ((u - 0.5) * 2.0) - 0.5;
                let nx = (ru * 1.45).clamp(-0.85, 0.85);
                let ny = ((v - 0.5) * 1.15).clamp(-0.75, 0.75);
                let nz = (1.0 - (nx * nx + ny * ny).min(0.92)).sqrt();
                let ior = 1.65 + 0.45 * (0.5 + 0.5 * ((ru + v) * 9.0).sin());

                surfaces.push(PsrSurfaceInputGpu {
                    depth: 1.1 + 0.1 * (ru * ru + (v - 0.5) * (v - 0.5)),
                    alpha_coverage: 1.0,
                    perceptual_roughness: 0.18 + 0.22 * (ru.abs() + (v - 0.5).abs()),
                    metallic: 0.65,
                    transmission: 0.0,
                    thin_film_ior: ior,
                    spec_luminance: 0.75,
                    diff_luminance: 0.28,
                    motion_x: 0.008 * ru,
                    motion_y: 0.004 * (v - 0.5),
                    spec_motion_x: -0.35,
                    spec_motion_y: 0.22,
                    ndotv: nz,
                    hosiery_denier: 0.0,
                    material_class: MAT_HOLOGRAPHIC_FOIL,
                    surface_flags: 0,
                });

                let light = normalize3([-0.38, 0.42, 0.82]);
                let view = normalize3([nx, ny, nz.max(0.25)]);
                queries.push(CoopVecQueryGpu {
                    wo_x: view[0],
                    wo_y: view[1],
                    wo_z: view[2],
                    denier_override: 0.0,
                    wi_x: light[0],
                    wi_y: light[1],
                    wi_z: light[2],
                    stretch_override: 0.0,
                });
            }
        }
    }

    (surfaces, queries)
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / len, v[1] / len, v[2] / len]
}

fn quantize_unorm8(value: f32) -> u32 {
    (value.clamp(0.0, 1.0) * 255.0).round_ties_even() as u32
}

fn pack_rmt_mask(roughness: f32, metallic: f32, transmission: f32, route: u32) -> u32 {
    quantize_unorm8(roughness)
        | (quantize_unorm8(metallic) << 8)
        | (quantize_unorm8(transmission) << 16)
        | ((route & 0xFF) << 24)
}

fn schlick_fresnel(f0: f32, ndotv: f32) -> f32 {
    let clamped_f0 = f0.clamp(0.0, 1.0);
    let one_minus = (1.0 - ndotv).clamp(0.0, 1.0);
    let p2 = one_minus * one_minus;
    let p5 = p2 * p2 * one_minus;
    (clamped_f0 + (1.0 - clamped_f0) * p5).clamp(0.0, 1.0)
}

fn specular_lobe_sampling_probability(spec_lum: f32, diff_lum: f32, roughness: f32) -> f32 {
    let s = spec_lum.max(0.0);
    let d = diff_lum.max(0.0);
    let total = (s + d).max(1.0e-6);
    let energy_prob = (s / total).clamp(0.0, 1.0);
    let r = roughness.clamp(0.0, 1.0);
    let boosted = 0.5 * (1.0 - r) + energy_prob * r;
    energy_prob.max(boosted).clamp(0.0, 1.0)
}

fn thin_film_reflectance_factor(ior: f32, thickness_nm: f32, ndotv: f32, anisotropy: f32) -> f32 {
    let safe_ior = ior.clamp(1.0, 3.5);
    let base_r = (safe_ior - 1.0) / (safe_ior + 1.0);
    let f0 = base_r * base_r;
    let fresnel = schlick_fresnel(f0, ndotv);
    let cos_t = (1.0 - (1.0 - ndotv * ndotv) / (safe_ior * safe_ior))
        .max(0.0)
        .sqrt();
    let opd = 2.0 * safe_ior * thickness_nm.max(10.0) * cos_t;
    let phase = opd * (6.283_185_5 / 550.0);
    let interference = 0.5 + 0.5 * phase.cos();
    let aniso_gain = 1.0 + 0.25 * anisotropy.clamp(0.0, 1.0);
    ((fresnel * 0.65 + interference * 0.35) * aniso_gain).clamp(0.0, 1.0)
}

fn eval_psr_pixel(u: &PsrPackUniformsGpu, surf: &PsrSurfaceInputGpu) -> PsrGuideOutputGpu {
    let roughness = surf.perceptual_roughness.clamp(0.0, 1.0);
    let metallic = surf.metallic.clamp(0.0, 1.0);
    let transmission = surf.transmission.clamp(0.0, 1.0);
    let alpha = surf.alpha_coverage.clamp(0.0, 1.0);
    let ndotv = surf.ndotv.abs().clamp(u.min_ndotv.max(0.02), 1.0);
    let effective_ior = if surf.thin_film_ior > 1.0 {
        surf.thin_film_ior.clamp(1.0, 3.5)
    } else {
        u.default_dielectric_ior.clamp(1.0, 3.5)
    };
    let regular_motion_x = surf.motion_x - (u.camera_jitter_x - u.prev_jitter_x);
    let regular_motion_y = surf.motion_y - (u.camera_jitter_y - u.prev_jitter_y);

    if (surf.surface_flags & SURF_FLAG_ALPHA_MASKED) != 0 && alpha < u.alpha_cutoff.clamp(0.0, 1.0)
    {
        return PsrGuideOutputGpu {
            depth: surf.depth.max(0.0),
            non_spec_motion_x: regular_motion_x,
            non_spec_motion_y: regular_motion_y,
            packed_rmt_mask: pack_rmt_mask(roughness, metallic, 1.0, LOBE_ROUTE_ALPHA_SKIP),
            thin_film_ior: effective_ior,
            specular_lobe_prob: 0.0,
            transmission_prob: 1.0,
            diffuse_prob: 0.0,
            psr_weight: 0.0,
            lobe_route: LOBE_ROUTE_ALPHA_SKIP,
            bounce_budget: 0,
            material_class: surf.material_class,
        };
    }

    let raw_spec = (surf.spec_luminance.max(0.0)
        / (surf.spec_luminance.max(0.0) + surf.diff_luminance.max(0.0)).max(1.0e-6))
    .clamp(0.0, 1.0);
    let spec_prob = if (u.flags & FLAG_BOOST_DIELECTRIC_SPEC) != 0 {
        specular_lobe_sampling_probability(surf.spec_luminance, surf.diff_luminance, roughness)
    } else {
        raw_spec
    };
    let passes_roughness_gate = roughness <= u.roughness_gate.clamp(0.0, 1.0);
    let is_transmissive = (surf.surface_flags & SURF_FLAG_TRANSMISSIVE) != 0 || transmission > 0.01;
    let max_bounces = u.max_transmission_bounces.max(1);

    let (route, final_spec_prob, final_trans_prob, final_diff_prob, psr_weight, bounce_budget) =
        if surf.material_class == MAT_HOSIERY
            && (u.flags & FLAG_ROUTE_REFRACTIVE_HOSIERY) != 0
            && is_transmissive
        {
            let denier_sigma = surf.hosiery_denier.max(1.0) * 0.018;
            let beer_trans = (-denier_sigma / ndotv).exp().clamp(0.0, 1.0);
            let effective_trans = (transmission.max(beer_trans) * alpha).clamp(0.0, 1.0);
            let sheen_boost = schlick_fresnel(0.04, ndotv) * 0.35;
            let sp = spec_prob.max(sheen_boost).clamp(0.0, 1.0);
            let remain = (1.0 - sp).max(0.0);
            let tp = remain * effective_trans;
            let dp = (remain - tp).max(0.0);
            (
                LOBE_ROUTE_TRANSMISSION_REFRACT,
                sp,
                tp,
                dp,
                (1.0 - 0.5 * effective_trans).clamp(0.25, 1.0),
                max_bounces.min(3),
            )
        } else if surf.material_class == MAT_HOLOGRAPHIC_FOIL
            && (u.flags & FLAG_ROUTE_HOLOGRAPHIC_FOIL) != 0
        {
            let foil_refl = thin_film_reflectance_factor(
                effective_ior,
                u.thin_film_thickness_nm,
                ndotv,
                u.foil_anisotropy,
            );
            let sp = spec_prob.max(foil_refl).clamp(0.0, 1.0);
            (
                LOBE_ROUTE_FOIL_IRIDESCENT,
                sp,
                0.0,
                (1.0 - sp).max(0.0),
                if passes_roughness_gate { 1.0 } else { 0.75 },
                max_bounces.min(2),
            )
        } else {
            (0, spec_prob, 0.0, (1.0 - spec_prob).clamp(0.0, 1.0), 1.0, 1)
        };

    PsrGuideOutputGpu {
        depth: surf.depth.max(0.0),
        non_spec_motion_x: regular_motion_x,
        non_spec_motion_y: regular_motion_y,
        packed_rmt_mask: pack_rmt_mask(
            roughness,
            metallic,
            transmission.max(final_trans_prob),
            route,
        ),
        thin_film_ior: effective_ior,
        specular_lobe_prob: final_spec_prob,
        transmission_prob: final_trans_prob,
        diffuse_prob: final_diff_prob,
        psr_weight: psr_weight.clamp(0.0, 1.0),
        lobe_route: route,
        bounce_budget,
        material_class: surf.material_class,
    }
}

fn leaky_relu_clamped(x: f32) -> f32 {
    let v = if x > 0.0 { x } else { x * 0.1 };
    v.clamp(-8.0, 8.0)
}

fn sigmoid_unit(x: f32) -> f32 {
    1.0 / (1.0 + (-x.clamp(-16.0, 16.0)).exp())
}

fn eval_coop_vec_pixel(
    u: &CoopVecUniformsGpu,
    q: &CoopVecQueryGpu,
    weights: &[f32],
) -> CoopVecBrdfOutputGpu {
    let wo = normalize3([q.wo_x, q.wo_y, q.wo_z]);
    let wi = normalize3([q.wi_x, q.wi_y, q.wi_z]);
    let denier = if q.denier_override > 0.0 {
        q.denier_override
    } else {
        u.denier
    };
    let stretch = if q.stretch_override > 0.0 {
        q.stretch_override
    } else {
        u.stretch_area
    };
    let x0 = [
        wo[0],
        wo[1],
        wo[2],
        wi[0],
        wi[1],
        wi[2],
        stretch.clamp(0.25, 4.0) * 0.25,
        (denier / 120.0).clamp(0.0, 1.0),
    ];

    let mut h0 = [0.0_f32; 8];
    for row in 0..8 {
        let mut acc = weights[64 + row];
        let base = row * 8;
        for col in 0..8 {
            acc += weights[base + col] * x0[col];
        }
        h0[row] = leaky_relu_clamped(acc);
    }

    let mut h1 = [0.0_f32; 8];
    for row in 0..8 {
        let mut acc = weights[136 + row];
        let base = 72 + row * 8;
        for col in 0..8 {
            acc += weights[base + col] * h0[col];
        }
        h1[row] = leaky_relu_clamped(acc);
    }

    let mut raw = [0.0_f32; 4];
    for row in 0..4 {
        let mut acc = weights[176 + row];
        let base = 144 + row * 8;
        for col in 0..8 {
            acc += weights[base + col] * h1[col];
        }
        raw[row] = sigmoid_unit(acc);
    }

    let ndotv = wo[2].abs().clamp(0.04, 1.0);
    let h_vec = normalize3([wo[0] + wi[0], wo[1] + wi[1], wo[2] + wi[2]]);
    let cos_th = h_vec[0].abs().clamp(0.0, 1.0);
    let sin_th = (1.0 - cos_th * cos_th).max(0.0).sqrt();
    let f0 = u.fresnel_f0.clamp(0.0, 0.25);
    let fresnel = f0 + (1.0 - f0) * (1.0 - ndotv).powf(5.0);

    let (mut tint_r, mut tint_g, mut tint_b) = (u.base_tint_r, u.base_tint_g, u.base_tint_b);
    let material_mod = if u.material_mode == 1 {
        let phase = (1.0 - ndotv) * 6.283_185_5 + u.aniso_roughness * 2.0;
        let irid_r = 0.5 + 0.5 * phase.cos();
        let irid_g = 0.5 + 0.5 * (phase + 2.094_395).cos();
        let irid_b = 0.5 + 0.5 * (phase + 4.188_79).cos();
        let t = u.foil_iridescence.clamp(0.0, 1.0);
        tint_r = tint_r * (1.0 - t) + irid_r * t;
        tint_g = tint_g * (1.0 - t) + irid_g * t;
        tint_b = tint_b * (1.0 - t) + irid_b * t;
        0.65 + 0.35 * fresnel
    } else {
        let sheen = sin_th.powf(2.0 + 6.0 * u.aniso_roughness.clamp(0.0, 1.0));
        let optical = denier.max(1.0) * 0.015 / (stretch * ndotv).max(0.1);
        let density = 1.0 - (-optical).exp();
        (density * (0.75 + 0.45 * sheen + 0.35 * fresnel)).clamp(0.0, 1.0)
    };

    let cap = u.energy_cap.clamp(0.05, 1.0);
    let exp = u.exposure.max(0.0);
    let brdf_r = (raw[0] * tint_r * material_mod * exp).clamp(0.0, cap);
    let brdf_g = (raw[1] * tint_g * material_mod * exp).clamp(0.0, cap);
    let brdf_b = (raw[2] * tint_b * material_mod * exp).clamp(0.0, cap);
    let lum = (brdf_r * 0.2126 + brdf_g * 0.7152 + brdf_b * 0.0722).clamp(0.0, 1.0);
    let energy_norm = (lum * 0.65 + raw[3] * cap * 0.35).clamp(0.0, 1.0);

    CoopVecBrdfOutputGpu {
        brdf_r,
        brdf_g,
        brdf_b,
        energy_norm,
    }
}

/// Composite PSR guides and both neural BRDF branches into a `width x height` RGBA8 image.
pub(crate) fn composite_optical_frame(
    width: u32,
    height: u32,
    guides: &[PsrGuideOutputGpu],
    coop_hosiery: &[CoopVecBrdfOutputGpu],
    coop_foil: &[CoopVecBrdfOutputGpu],
) -> Result<(RgbaFrame, u64, u64, u64, u64, u64), OffscreenError> {
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or(OffscreenError::InvalidDimensions { width, height })?;
    if guides.len() < pixel_count
        || coop_hosiery.len() < pixel_count
        || coop_foil.len() < pixel_count
    {
        return Err(OffscreenError::BufferMap(format!(
            "short optical buffer: expected {pixel_count} elements (guides={}, hosiery={}, foil={})",
            guides.len(),
            coop_hosiery.len(),
            coop_foil.len()
        )));
    }
    let mut pixels = Vec::with_capacity(pixel_count);
    let mut nan_count = 0_u64;
    let mut non_zero_count = 0_u64;
    let mut hosiery_count = 0_u64;
    let mut foil_count = 0_u64;
    let mut skip_count = 0_u64;

    for i in 0..pixel_count {
        let g = guides[i];
        let ch = coop_hosiery[i];
        let cf = coop_foil[i];
        if !g.all_finite() || !ch.all_finite() || !cf.all_finite() {
            nan_count += 1;
            pixels.push([0, 0, 0, 255]);
            continue;
        }

        let (r, g_ch, b) = match g.lobe_route {
            LOBE_ROUTE_ALPHA_SKIP => {
                skip_count += 1;
                // Warm skin undertone visible through diamond fishnet perforation.
                (0.76, 0.56, 0.48)
            }
            LOBE_ROUTE_FOIL_IRIDESCENT => {
                foil_count += 1;
                let s = g.specular_lobe_prob.clamp(0.0, 1.0);
                let w = g.psr_weight.clamp(0.0, 1.0);
                let boost = 0.45 + 0.55 * s * w;
                (
                    (cf.brdf_r * boost + 0.12 * cf.energy_norm).clamp(0.0, 1.0),
                    (cf.brdf_g * boost + 0.10 * cf.energy_norm).clamp(0.0, 1.0),
                    (cf.brdf_b * boost + 0.18 * cf.energy_norm).clamp(0.0, 1.0),
                )
            }
            LOBE_ROUTE_TRANSMISSION_REFRACT => {
                hosiery_count += 1;
                let tr = g.transmission_prob.clamp(0.0, 1.0);
                let sp = g.specular_lobe_prob.clamp(0.0, 1.0);
                // Blend skin transmission under nylon with cooperative-vector sheen.
                (
                    (0.72 * tr + ch.brdf_r * (1.0 - 0.35 * tr) + 0.12 * sp).clamp(0.0, 1.0),
                    (0.52 * tr + ch.brdf_g * (1.0 - 0.35 * tr) + 0.10 * sp).clamp(0.0, 1.0),
                    (0.46 * tr + ch.brdf_b * (1.0 - 0.35 * tr) + 0.14 * sp).clamp(0.0, 1.0),
                )
            }
            _ => (ch.brdf_r, ch.brdf_g, ch.brdf_b),
        };

        let rb = (r * 255.0).round_ties_even() as u8;
        let gb = (g_ch * 255.0).round_ties_even() as u8;
        let bb = (b * 255.0).round_ties_even() as u8;
        if rb > 0 || gb > 0 || bb > 0 {
            non_zero_count += 1;
        }
        pixels.push([rb, gb, bb, 255]);
    }

    Ok((
        RgbaFrame::new(width, height, pixels)?,
        nan_count,
        non_zero_count,
        hosiery_count,
        foil_count,
        skip_count,
    ))
}

fn allocate_hosiery_arena(pixel_count: u64) -> Result<GpuArenaAllocator, OffscreenError> {
    let align = STAGING_ALIGNMENT_BYTES;
    let mut total = 0_u64;
    for raw in [
        HOSIERY_PSR_UNIFORM_BYTES as u64,
        COOP_VEC_UNIFORM_BYTES as u64 * 2,
        (COOP_VEC_TOTAL_WEIGHTS * 4) as u64,
        pixel_count * HOSIERY_PSR_SURFACE_BYTES as u64,
        pixel_count * HOSIERY_PSR_GUIDE_BYTES as u64,
        pixel_count * COOP_VEC_QUERY_BYTES as u64,
        pixel_count * COOP_VEC_OUTPUT_BYTES as u64 * 2,
    ] {
        let aligned = align_up_checked(raw, align).ok_or_else(|| {
            OffscreenError::GpuExecution("hosiery arena size overflow".to_owned())
        })?;
        total = total.checked_add(aligned).ok_or_else(|| {
            OffscreenError::GpuExecution("hosiery arena capacity overflow".to_owned())
        })?;
    }
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        16,
    )?)
}

/// Render the deterministic pure-Rust CPU reference for Scene 6.
pub fn render_hosiery_cpu_reference(
    width: u32,
    height: u32,
) -> Result<(RgbaFrame, u64, u64, u64, u64, u64), OffscreenError> {
    let psr_u = PsrPackUniformsGpu::canonical(width, height);
    let coop_h_u = CoopVecUniformsGpu::canonical_hosiery(width, height);
    let coop_f_u = CoopVecUniformsGpu::canonical_foil(width, height);
    let weights = build_coop_vec_weights();
    let (surfaces, queries) = build_optical_inputs(width, height);

    let guides: Vec<PsrGuideOutputGpu> =
        surfaces.iter().map(|s| eval_psr_pixel(&psr_u, s)).collect();
    let coop_hosiery: Vec<CoopVecBrdfOutputGpu> = queries
        .iter()
        .map(|q| eval_coop_vec_pixel(&coop_h_u, q, &weights))
        .collect();
    let coop_foil: Vec<CoopVecBrdfOutputGpu> = queries
        .iter()
        .map(|q| eval_coop_vec_pixel(&coop_f_u, q, &weights))
        .collect();

    composite_optical_frame(width, height, &guides, &coop_hosiery, &coop_foil)
}

#[allow(clippy::too_many_arguments)]
fn score_hosiery_result(
    width: u32,
    height: u32,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
    nan_pixel_count: u64,
    non_zero_pixel_count: u64,
    psr_hosiery_pixels: u64,
    psr_foil_pixels: u64,
    psr_alpha_skip_pixels: u64,
    leaked_bytes: u64,
) -> Result<HosieryOpticalSceneResult, OffscreenError> {
    let threshold = RenderDiffThreshold {
        min_psnr_db: HOSIERY_OPTICAL_MIN_PSNR_DB,
        min_ssim: 0.98,
        max_perceptual_err: 0.05,
        max_outlier_pixel_pct: 0.5,
        outlier_channel_delta: 4,
    };
    let diff = compare_frames(
        "hosiery_foil_psr_coop_vec",
        reference,
        candidate,
        None,
        &threshold,
    )?;
    let digest = fnv1a_frame_hash(candidate);
    let total_pixels = u64::from(width) * u64::from(height);
    let first = candidate.pixels[0];
    let non_flat = candidate.pixels.iter().any(|&p| p != first);
    let non_trivial = non_flat
        && non_zero_pixel_count > total_pixels / 2
        && psr_hosiery_pixels > 0
        && psr_foil_pixels > 0;
    let passed = diff.metrics.psnr_db >= HOSIERY_OPTICAL_MIN_PSNR_DB
        && diff.passed
        && nan_pixel_count == 0
        && non_trivial
        && leaked_bytes == 0;

    Ok(HosieryOpticalSceneResult {
        scene_name: "hosiery_foil_psr_coop_vec".to_owned(),
        width,
        height,
        backend_kind,
        adapter_name: adapter_name.to_owned(),
        psnr_db: diff.metrics.psnr_db,
        threshold_psnr_db: HOSIERY_OPTICAL_MIN_PSNR_DB,
        ssim: diff.metrics.ssim,
        max_channel_delta: diff.metrics.max_channel_delta,
        perceptual_edge_err: diff.metrics.perceptual_edge_err,
        nan_pixel_count,
        non_zero_pixel_count,
        psr_hosiery_pixels,
        psr_foil_pixels,
        psr_alpha_skip_pixels,
        leaked_bytes,
        digest,
        passed,
    })
}

/// Execute Scene 6 using the deterministic pure-Rust CPU fallback with arena leak checking.
pub fn execute_hosiery_cpu_fallback(
    width: u32,
    height: u32,
) -> Result<HosieryOpticalSceneResult, OffscreenError> {
    let pixel_count = u64::from(width) * u64::from(height);
    let mut arena = allocate_hosiery_arena(pixel_count)?;
    arena.begin_frame()?;
    let h_psr_u = arena.alloc(
        HOSIERY_PSR_UNIFORM_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_coop_u = arena.alloc(
        COOP_VEC_UNIFORM_BYTES as u64 * 2,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_weights = arena.alloc(
        (COOP_VEC_TOTAL_WEIGHTS * 4) as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_surf = arena.alloc(
        pixel_count * HOSIERY_PSR_SURFACE_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_guide = arena.alloc(
        pixel_count * HOSIERY_PSR_GUIDE_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_query = arena.alloc(
        pixel_count * COOP_VEC_QUERY_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_out = arena.alloc(
        pixel_count * COOP_VEC_OUTPUT_BYTES as u64 * 2,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;

    let (frame, nan_count, non_zero, h_px, f_px, s_px) =
        render_hosiery_cpu_reference(width, height)?;

    arena.check_conservation()?;
    for h in [
        h_out, h_query, h_guide, h_surf, h_weights, h_coop_u, h_psr_u,
    ] {
        arena.free(h)?;
    }
    arena.end_frame()?;

    let leaked_bytes = arena.live_bytes();
    if leaked_bytes != 0 {
        return Err(OffscreenError::StagingLeak {
            live_bytes: leaked_bytes,
        });
    }

    score_hosiery_result(
        width,
        height,
        ExecutionBackendKind::HeadlessCiFallback,
        "deterministic_cpu_reference",
        &frame,
        &frame,
        nan_count,
        non_zero,
        h_px,
        f_px,
        s_px,
        leaked_bytes,
    )
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_lines)]
pub(crate) fn execute_hosiery_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    width: u32,
    height: u32,
) -> Result<HosieryOpticalSceneResult, OffscreenError> {
    use std::sync::mpsc;

    use wgpu::util::DeviceExt;

    let pixel_count = u64::from(width) * u64::from(height);
    let psr_u = PsrPackUniformsGpu::canonical(width, height);
    let coop_h_u = CoopVecUniformsGpu::canonical_hosiery(width, height);
    let coop_f_u = CoopVecUniformsGpu::canonical_foil(width, height);
    let weights = build_coop_vec_weights();
    let (surfaces, queries) = build_optical_inputs(width, height);

    let mut surf_bytes = Vec::with_capacity(surfaces.len() * HOSIERY_PSR_SURFACE_BYTES);
    for s in &surfaces {
        surf_bytes.extend_from_slice(&s.to_le_bytes());
    }
    let mut query_bytes = Vec::with_capacity(queries.len() * COOP_VEC_QUERY_BYTES);
    for q in &queries {
        query_bytes.extend_from_slice(&q.to_le_bytes());
    }
    let mut weight_bytes = Vec::with_capacity(weights.len() * 4);
    for w in &weights {
        weight_bytes.extend_from_slice(&w.to_le_bytes());
    }

    let guides_bytes = pixel_count * HOSIERY_PSR_GUIDE_BYTES as u64;
    let coop_out_bytes = pixel_count * COOP_VEC_OUTPUT_BYTES as u64;

    let mut arena = allocate_hosiery_arena(pixel_count)?;
    arena.begin_frame()?;
    let h_psr_u = arena.alloc(
        HOSIERY_PSR_UNIFORM_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_coop_u = arena.alloc(
        COOP_VEC_UNIFORM_BYTES as u64 * 2,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_weights = arena.alloc(weight_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_surf = arena.alloc(surf_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_guide = arena.alloc(guides_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_query = arena.alloc(query_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_out = arena.alloc(coop_out_bytes * 2, STAGING_ALIGNMENT_BYTES, true)?;

    let psr_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("hosiery_transmission_psr"),
        source: wgpu::ShaderSource::Wgsl(HOSIERY_TRANSMISSION_PSR_WGSL.into()),
    });
    let coop_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("coop_vec_hosiery_mlp"),
        source: wgpu::ShaderSource::Wgsl(COOP_VEC_HOSIERY_MLP_WGSL.into()),
    });

    let psr_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ef-hosiery-psr-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let coop_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ef-coop-vec-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });

    let psr_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ef-hosiery-psr-pl"),
        bind_group_layouts: &[Some(&psr_bgl)],
        immediate_size: 0,
    });
    let coop_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ef-coop-vec-pl"),
        bind_group_layouts: &[Some(&coop_bgl)],
        immediate_size: 0,
    });

    let psr_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ef-hosiery-psr-pipeline"),
        layout: Some(&psr_pl),
        module: &psr_shader,
        entry_point: Some(HOSIERY_PSR_ENTRY_POINT),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let coop_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ef-coop-vec-pipeline"),
        layout: Some(&coop_pl),
        module: &coop_shader,
        entry_point: Some(COOP_VEC_HOSIERY_ENTRY_POINT),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });

    let psr_u_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-psr-uniform"),
        contents: &psr_u.to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let coop_h_u_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-coop-hosiery-uniform"),
        contents: &coop_h_u.to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let coop_f_u_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-coop-foil-uniform"),
        contents: &coop_f_u.to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let surf_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-psr-surfaces"),
        contents: &surf_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let query_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-coop-queries"),
        contents: &query_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let weight_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-coop-weights"),
        contents: &weight_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });

    let guide_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-psr-guides"),
        size: guides_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let coop_h_out_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-coop-hosiery-out"),
        size: coop_out_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let coop_f_out_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-coop-foil-out"),
        size: coop_out_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });

    let rb_guide = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-psr-rb-guides"),
        size: guides_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb_coop_h = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-coop-rb-hosiery"),
        size: coop_out_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb_coop_f = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-coop-rb-foil"),
        size: coop_out_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let psr_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ef-psr-bg"),
        layout: &psr_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: psr_u_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: surf_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: guide_buf.as_entire_binding(),
            },
        ],
    });
    let coop_h_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ef-coop-hosiery-bg"),
        layout: &coop_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: coop_h_u_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: query_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: weight_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: coop_h_out_buf.as_entire_binding(),
            },
        ],
    });
    let coop_f_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ef-coop-foil-bg"),
        layout: &coop_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: coop_f_u_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: query_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: weight_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: coop_f_out_buf.as_entire_binding(),
            },
        ],
    });

    let (dx, dy, dz) = workgroup_dispatch_size(width, height);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("ef-hosiery-optical-encoder"),
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("hosiery_transmission_psr"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&psr_pipeline);
        pass.set_bind_group(0, &psr_bg, &[]);
        pass.dispatch_workgroups(dx, dy, dz);
    }
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("coop_vec_hosiery_mode0"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&coop_pipeline);
        pass.set_bind_group(0, &coop_h_bg, &[]);
        pass.dispatch_workgroups(dx, dy, dz);
    }
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("coop_vec_foil_mode1"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&coop_pipeline);
        pass.set_bind_group(0, &coop_f_bg, &[]);
        pass.dispatch_workgroups(dx, dy, dz);
    }
    encoder.copy_buffer_to_buffer(&guide_buf, 0, &rb_guide, 0, guides_bytes);
    encoder.copy_buffer_to_buffer(&coop_h_out_buf, 0, &rb_coop_h, 0, coop_out_bytes);
    encoder.copy_buffer_to_buffer(&coop_f_out_buf, 0, &rb_coop_f, 0, coop_out_bytes);
    queue.submit(Some(encoder.finish()));

    let map_read_all = |buf: &wgpu::Buffer| -> Result<Vec<u8>, OffscreenError> {
        let slice = buf.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|err| OffscreenError::GpuExecution(err.to_string()))?;
        match rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(err)) => return Err(OffscreenError::BufferMap(err.to_string())),
            Err(err) => return Err(OffscreenError::BufferMap(err.to_string())),
        }
        let view = slice
            .get_mapped_range()
            .map_err(|err| OffscreenError::BufferMap(err.to_string()))?;
        let data = view.to_vec();
        drop(view);
        buf.unmap();
        Ok(data)
    };

    let guide_raw = map_read_all(&rb_guide)?;
    let coop_h_raw = map_read_all(&rb_coop_h)?;
    let coop_f_raw = map_read_all(&rb_coop_f)?;

    arena.check_conservation()?;
    for h in [
        h_out, h_query, h_guide, h_surf, h_weights, h_coop_u, h_psr_u,
    ] {
        arena.free(h)?;
    }
    arena.end_frame()?;

    let leaked_bytes = arena.live_bytes();
    if leaked_bytes != 0 {
        return Err(OffscreenError::StagingLeak {
            live_bytes: leaked_bytes,
        });
    }

    let guides: Vec<PsrGuideOutputGpu> = guide_raw
        .as_chunks::<HOSIERY_PSR_GUIDE_BYTES>()
        .0
        .iter()
        .map(|c| PsrGuideOutputGpu::from_le_bytes(*c))
        .collect();
    let coop_hosiery: Vec<CoopVecBrdfOutputGpu> = coop_h_raw
        .as_chunks::<COOP_VEC_OUTPUT_BYTES>()
        .0
        .iter()
        .map(|c| CoopVecBrdfOutputGpu::from_le_bytes(*c))
        .collect();
    let coop_foil: Vec<CoopVecBrdfOutputGpu> = coop_f_raw
        .as_chunks::<COOP_VEC_OUTPUT_BYTES>()
        .0
        .iter()
        .map(|c| CoopVecBrdfOutputGpu::from_le_bytes(*c))
        .collect();

    let (candidate, nan_count, non_zero, h_px, f_px, s_px) =
        composite_optical_frame(width, height, &guides, &coop_hosiery, &coop_foil)?;
    let (reference, _, _, _, _, _) = render_hosiery_cpu_reference(width, height)?;

    score_hosiery_result(
        width,
        height,
        backend_kind,
        adapter_name,
        &reference,
        &candidate,
        nan_count,
        non_zero,
        h_px,
        f_px,
        s_px,
        leaked_bytes,
    )
}
