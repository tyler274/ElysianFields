//! RTX 4090 Scene 11: 256×256 live compute volumetric Fresnel/scanline holographic summon
//! silhouette + dual-layer sheer silk/fishnet hosiery anisotropy + iridescent card-foil
//! specular lobe.
//!
//! All WGSL compilation passes through [`ef_shader_lab::reflector::validate_and_reflect_wgsl`]
//! with zero optional extensions and a 16-byte-aligned 64-byte uniform block verified via
//! [`ef_shader_lab::reflect_struct_layout`].

use ef_cloth_hair_sim::{HosieryPreset, evaluate_fishnet_coverage, evaluate_hosiery_transmittance};
use ef_diff_render::{RenderDiffThreshold, RgbaFrame, compare_frames, fnv1a_frame_hash};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use ef_gpu_offscreen::{CANONICAL_CAPTURE_SIZE, WebGpuContract};
use ef_render_pathtrace::TargetProfile;
use ef_shader_lab::{ShaderValidationReport, reflect_struct_layout, validate_and_reflect_wgsl};
use serde::{Deserialize, Serialize};
use wgpu::util::DeviceExt;

use crate::error::HoloSummonRenderError;
use crate::gpu_ctx::{
    ARENA_ALIGNMENT_BYTES, GpuAdapterSummary, GpuContextHandle, map_read_buffer,
    validate_capture_dims, workgroup_dispatch_2d,
};

/// Embedded strictly-core WGSL compute shader for Scene 11.
pub const HOLO_SUMMON_SCENE11_WGSL: &str = include_str!("scene11_holo_summon.wgsl");

/// Logical shader name passed to `ef-shader-lab`.
pub const SCENE11_SHADER_NAME: &str = "holo_summon_scene11.wgsl";

/// WGSL uniform struct name verified by `ef-shader-lab::reflect_struct_layout`.
pub const SCENE11_UNIFORM_STRUCT_NAME: &str = "HoloSummonUniforms";

/// Canonical square capture size for Scene 11.
pub const SCENE11_DEFAULT_SIZE: u32 = 256;

/// WGSL compute entry point name for Scene 11.
pub const SCENE11_ENTRY_POINT: &str = "cs_holo_summon_render";

/// Byte size of `HoloSummonUniforms` (64 bytes, 16-byte aligned).
pub const HOLO_SUMMON_UNIFORM_BYTES: usize = 64;

/// Minimum required PSNR (dB) versus the pure-Rust CPU reference.
pub const SCENE11_MIN_PSNR_DB: f32 = 40.0;

/// Bitflag stored in `out_hdr[i].w` indicating volumetric holographic summon coverage.
pub const FLAG_HOLO_SILHOUETTE: u32 = 1;

/// Bitflag stored in `out_hdr[i].w` indicating fishnet fabric specular enabled (`coverage >= cutoff`).
pub const FLAG_HOSIERY_SPEC_ACTIVE: u32 = 2;

/// Bitflag stored in `out_hdr[i].w` indicating fishnet pore specular masked out (`coverage < cutoff`).
pub const FLAG_HOSIERY_SPEC_MASKED: u32 = 4;

/// Bitflag stored in `out_hdr[i].w` indicating iridescent card-foil pedestal coverage.
pub const FLAG_FOIL_CARD: u32 = 8;

/// Host mirror of `HoloSummonUniforms` matching the WGSL ABI byte-for-byte.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HoloSummonUniforms {
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Volumetric raymarch step count (`4..=48`).
    pub march_steps: u32,
    /// Deterministic scene seed.
    pub seed: u32,
    /// Volumetric holographic summon intensity multiplier.
    pub holo_intensity: f32,
    /// Vertical scanline frequency in radians per world unit.
    pub scanline_freq: f32,
    /// Scanline modulation depth (`0.0..=1.0`).
    pub scanline_strength: f32,
    /// Deterministic scanline phase offset.
    pub phase_time: f32,
    /// Inner sheer silk hosiery denier (`>= 5.0`).
    pub denier_sheer: f32,
    /// Anisotropic silk/fishnet sheen exponent factor (`0.0..=1.0`).
    pub anisotropic_ratio: f32,
    /// Outer fishnet alpha-masked specular cutoff (`0.05..=0.95`).
    pub alpha_cutoff: f32,
    /// Nyquist moire anti-aliasing strength (`0.0..=1.0`).
    pub moire_filter: f32,
    /// Iridescent card-foil pedestal intensity multiplier.
    pub foil_intensity: f32,
    /// Clearcoat GGX roughness (`0.06..=0.95`).
    pub coat_roughness: f32,
    /// Spectral iridescence phase shift.
    pub hue_shift: f32,
    /// Linear HDR exposure multiplier.
    pub exposure: f32,
}

impl HoloSummonUniforms {
    /// Canonical Scene 11 uniform configuration at the given dimensions.
    #[must_use]
    pub const fn canonical(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            march_steps: 20,
            seed: 0x0047_0011,
            holo_intensity: 1.15,
            scanline_freq: 38.0,
            scanline_strength: 0.34,
            phase_time: 0.75,
            denier_sheer: 15.0,
            anisotropic_ratio: 0.78,
            alpha_cutoff: 0.35,
            moire_filter: 0.42,
            foil_intensity: 1.08,
            coat_roughness: 0.22,
            hue_shift: 0.21,
            exposure: 1.15,
        }
    }

    /// Validate all uniform bounds and reject non-finite values.
    pub fn validate(&self) -> Result<(), HoloSummonRenderError> {
        let _ = validate_capture_dims(self.width, self.height)?;
        if !(4..=48).contains(&self.march_steps) {
            return Err(HoloSummonRenderError::InvalidUniform {
                name: "march_steps",
                reason: "must be in 4..=48",
            });
        }
        for (name, val) in [
            ("holo_intensity", self.holo_intensity),
            ("scanline_freq", self.scanline_freq),
            ("scanline_strength", self.scanline_strength),
            ("phase_time", self.phase_time),
            ("denier_sheer", self.denier_sheer),
            ("anisotropic_ratio", self.anisotropic_ratio),
            ("alpha_cutoff", self.alpha_cutoff),
            ("moire_filter", self.moire_filter),
            ("foil_intensity", self.foil_intensity),
            ("coat_roughness", self.coat_roughness),
            ("hue_shift", self.hue_shift),
            ("exposure", self.exposure),
        ] {
            if !val.is_finite() {
                return Err(HoloSummonRenderError::InvalidUniform {
                    name,
                    reason: "must be finite",
                });
            }
        }
        if self.denier_sheer < 5.0 {
            return Err(HoloSummonRenderError::InvalidUniform {
                name: "denier_sheer",
                reason: "must be >= 5.0",
            });
        }
        if !(0.05..=0.95).contains(&self.alpha_cutoff) {
            return Err(HoloSummonRenderError::InvalidUniform {
                name: "alpha_cutoff",
                reason: "must be in 0.05..=0.95",
            });
        }
        if self.exposure <= 0.0 {
            return Err(HoloSummonRenderError::InvalidUniform {
                name: "exposure",
                reason: "must be > 0.0",
            });
        }
        Ok(())
    }

    /// Encode into exact 64-byte little-endian WGSL layout.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; HOLO_SUMMON_UNIFORM_BYTES] {
        let mut out = [0_u8; HOLO_SUMMON_UNIFORM_BYTES];
        out[0..4].copy_from_slice(&self.width.to_le_bytes());
        out[4..8].copy_from_slice(&self.height.to_le_bytes());
        out[8..12].copy_from_slice(&self.march_steps.to_le_bytes());
        out[12..16].copy_from_slice(&self.seed.to_le_bytes());
        out[16..20].copy_from_slice(&self.holo_intensity.to_le_bytes());
        out[20..24].copy_from_slice(&self.scanline_freq.to_le_bytes());
        out[24..28].copy_from_slice(&self.scanline_strength.to_le_bytes());
        out[28..32].copy_from_slice(&self.phase_time.to_le_bytes());
        out[32..36].copy_from_slice(&self.denier_sheer.to_le_bytes());
        out[36..40].copy_from_slice(&self.anisotropic_ratio.to_le_bytes());
        out[40..44].copy_from_slice(&self.alpha_cutoff.to_le_bytes());
        out[44..48].copy_from_slice(&self.moire_filter.to_le_bytes());
        out[48..52].copy_from_slice(&self.foil_intensity.to_le_bytes());
        out[52..56].copy_from_slice(&self.coat_roughness.to_le_bytes());
        out[56..60].copy_from_slice(&self.hue_shift.to_le_bytes());
        out[60..64].copy_from_slice(&self.exposure.to_le_bytes());
        out
    }
}

/// Validate and reflect Scene 11 WGSL via `ef-shader-lab` and verify exact 64-byte
/// (16-byte-aligned) uniform ABI layout.
pub fn validate_scene11_shader() -> Result<ShaderValidationReport, HoloSummonRenderError> {
    let report = validate_and_reflect_wgsl(SCENE11_SHADER_NAME, HOLO_SUMMON_SCENE11_WGSL)?;
    let layout = reflect_struct_layout(
        SCENE11_SHADER_NAME,
        HOLO_SUMMON_SCENE11_WGSL,
        SCENE11_UNIFORM_STRUCT_NAME,
    )?;
    if layout.byte_size as usize != HOLO_SUMMON_UNIFORM_BYTES
        || !layout.byte_size.is_multiple_of(16)
    {
        return Err(HoloSummonRenderError::UniformAbiMismatch {
            struct_name: SCENE11_UNIFORM_STRUCT_NAME,
            expected: HOLO_SUMMON_UNIFORM_BYTES as u32,
            actual: layout.byte_size,
        });
    }
    Ok(report)
}

/// Verification result emitted by RTX 4090 Scene 11.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene11HoloSummonResult {
    /// Logical scene identifier.
    pub scene_name: String,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Volumetric raymarch steps per pixel.
    pub march_steps: u32,
    /// Canonical desktop target profile from `ef-render-pathtrace`.
    pub target_profile: String,
    /// Baseline offscreen capture size referenced from `ef-gpu-offscreen`.
    pub offscreen_canonical_size: u32,
    /// Dual-layer sheer/fishnet preset labels from `ef-cloth-hair-sim`.
    pub hosiery_layer_presets: Vec<String>,
    /// Calibrated sheer silk baseline transmittance at frontal incidence (`cos_v = 0.85`).
    pub baseline_silk_transmittance: f32,
    /// Calibrated fine fishnet baseline cord coverage from `ef-cloth-hair-sim`.
    pub baseline_fishnet_coverage: f32,
    /// `ef-shader-lab` deterministic digest of the validated Scene 11 WGSL module.
    pub shader_digest: u64,
    /// Reflected uniform byte size (must be `64`, 16-byte aligned).
    pub uniform_byte_size: u32,
    /// Adapter summary label.
    pub adapter_name: String,
    /// `true` when executed via the graceful `skipped_no_adapter` CPU fallback.
    pub skipped_no_adapter: bool,
    /// Peak signal-to-noise ratio (dB) versus the pure-Rust CPU reference.
    pub psnr_db: f32,
    /// Minimum accepted PSNR threshold (dB).
    pub threshold_psnr_db: f32,
    /// Mean windowed luminance SSIM versus CPU reference.
    pub ssim: f32,
    /// Maximum absolute single-channel delta (`0..=255`).
    pub max_channel_delta: u8,
    /// Combined OKLab + Sobel edge perceptual error.
    pub perceptual_edge_err: f32,
    /// Count of HDR pixels containing any `NaN` or `Inf` component (must be `0`).
    pub nan_pixel_count: u64,
    /// Count of pixels contributing volumetric holographic summon silhouette glow.
    pub holo_silhouette_pixel_count: u64,
    /// Count of dual-layer hosiery pixels with fabric specular enabled (`coverage >= cutoff`).
    pub hosiery_spec_active_pixel_count: u64,
    /// Count of dual-layer hosiery pore pixels with specular masked out.
    pub hosiery_spec_masked_pixel_count: u64,
    /// Count of pixels hitting the iridescent foil card pedestal.
    pub foil_card_pixel_count: u64,
    /// Mean linear HDR luminance over the frame.
    pub mean_hdr_luminance: f32,
    /// Live staging arena bytes remaining after free & `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest of the RGBA8 output frame.
    pub digest: u64,
    /// `true` when parity, finiteness, coverage, non-triviality, and zero-leak gates all passed.
    pub passed: bool,
}

#[derive(Clone, Copy)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl Vec3 {
    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
    fn mix(self, o: Self, t: f32) -> Self {
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
        )
    }
}

fn safe_finite(x: f32, fallback: f32) -> f32 {
    if x.is_finite() && x.abs() < 1.0e12 {
        x
    } else {
        fallback
    }
}

fn clamp_rgb_finite(c: Vec3) -> Vec3 {
    Vec3::new(
        safe_finite(c.x, 0.0).clamp(0.0, 64.0),
        safe_finite(c.y, 0.0).clamp(0.0, 64.0),
        safe_finite(c.z, 0.0).clamp(0.0, 64.0),
    )
}

fn safe_normalize(v: Vec3, fallback: Vec3) -> Vec3 {
    let len2 = v.dot(v);
    if len2 > 1.0e-12 {
        v.scale(1.0 / len2.sqrt())
    } else {
        fallback
    }
}

fn smoothstep_manual(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = (edge1 - edge0).max(1.0e-5);
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lattice_dist(coord: f32, period: f32) -> f32 {
    let safe_p = period.max(0.05);
    let frac = coord / safe_p - (coord / safe_p).floor();
    frac.min(1.0 - frac) * safe_p
}

fn spectral_iridescence(phase: f32) -> Vec3 {
    let tau = std::f32::consts::TAU;
    Vec3::new(
        (0.5 + 0.5 * (tau * phase).cos()).clamp(0.0, 1.0),
        (0.5 + 0.5 * (tau * (phase + 0.333_333_3)).cos()).clamp(0.0, 1.0),
        (0.5 + 0.5 * (tau * (phase + 0.666_666_7)).cos()).clamp(0.0, 1.0),
    )
}

fn schlick_fresnel_vec3(cos_theta: f32, f0: Vec3) -> Vec3 {
    let omc = (1.0 - cos_theta).clamp(0.0, 1.0);
    let omc2 = omc * omc;
    let omc5 = omc2 * omc2 * omc;
    f0.add(Vec3::new(1.0, 1.0, 1.0).sub(f0).scale(omc5))
}

fn schlick_fresnel_scalar(cos_theta: f32, f0: f32) -> f32 {
    let omc = (1.0 - cos_theta).clamp(0.0, 1.0);
    let omc2 = omc * omc;
    f0 + (1.0 - f0) * (omc2 * omc2 * omc)
}

fn ggx_d(ndoth: f32, roughness: f32) -> f32 {
    let a = (roughness * roughness).max(0.02);
    let a2 = a * a;
    let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    a2 / (std::f32::consts::PI * d * d).max(0.0002)
}

fn linear_to_srgb_ch(x: f32) -> f32 {
    let c = safe_finite(x, 0.0).clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.max(0.000_001).powf(1.0 / 2.4) - 0.055
    }
}

fn to_u8_channel(x: f32) -> u8 {
    (x * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
}

fn card_bevel_normal(u: f32, v: f32, bevel_w: f32) -> Vec3 {
    let bw = bevel_w.clamp(0.02, 0.18);
    let edge_u = u.min(1.0 - u);
    let edge_v = v.min(1.0 - v);
    let edge = edge_u.min(edge_v);
    let outer_bevel = 1.0 - smoothstep_manual(0.0, bw, edge);
    let inner_dist = (edge - 0.12).abs();
    let inner_bevel = 1.0 - smoothstep_manual(0.0, bw * 0.55, inner_dist);
    let sx = if u < 0.5 { 1.0 } else { -1.0 };
    let sz = if v < 0.5 { 1.0 } else { -1.0 };
    let tilt = outer_bevel * 0.40 + inner_bevel * 0.22;
    let nx = if edge_u <= edge_v { sx * tilt } else { 0.0 };
    let nz = if edge_v < edge_u { sz * tilt } else { 0.0 };
    safe_normalize(Vec3::new(nx, 1.0, nz), Vec3::new(0.0, 1.0, 0.0))
}

fn eval_backdrop(rd: Vec3, hue_shift: f32) -> Vec3 {
    let up = (rd.y * 0.5 + 0.5).clamp(0.0, 1.0);
    let low = Vec3::new(0.03, 0.04, 0.09);
    let high = Vec3::new(0.09, 0.08, 0.18);
    let base = low.mix(high, up * up);
    let glow_dir = safe_normalize(Vec3::new(0.0, 0.35, -1.0), Vec3::new(0.0, 0.0, -1.0));
    let halo = rd.dot(glow_dir).max(0.0).powf(6.0);
    let tint = Vec3::new(0.10, 0.28, 0.48).mix(spectral_iridescence(hue_shift + 0.55), 0.35);
    clamp_rgb_finite(base.add(tint.scale(halo * 0.35)))
}

#[derive(Clone, Copy)]
struct HitCyl {
    hit: bool,
    t: f32,
    side: f32,
    py: f32,
    nx: f32,
    ny: f32,
    nz: f32,
}

#[allow(clippy::too_many_arguments)]
fn test_hosiery_cylinder(
    ro: Vec3,
    rd: Vec3,
    cx: f32,
    cz: f32,
    radius: f32,
    y_min: f32,
    y_max: f32,
    side: f32,
    mut best: HitCyl,
) -> HitCyl {
    let ox = ro.x - cx;
    let oz = ro.z - cz;
    let a = rd.x * rd.x + rd.z * rd.z;
    if a < 1.0e-6 {
        return best;
    }
    let b = 2.0 * (ox * rd.x + oz * rd.z);
    let c = ox * ox + oz * oz - radius * radius;
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return best;
    }
    let sdisc = disc.max(0.0).sqrt();
    let t0 = (-b - sdisc) / (2.0 * a);
    if t0 > 0.001 && t0 < best.t {
        let p = ro.add(rd.scale(t0));
        if p.y >= y_min && p.y <= y_max {
            let n = safe_normalize(
                Vec3::new(p.x - cx, 0.08 * (p.y - 0.55), p.z - cz),
                Vec3::new(0.0, 0.0, 1.0),
            );
            best.hit = true;
            best.t = t0;
            best.side = side;
            best.py = p.y;
            best.nx = n.x;
            best.ny = n.y;
            best.nz = n.z;
        }
    }
    best
}

fn holo_silhouette_density(p: Vec3) -> f32 {
    let ax = p.x.abs();
    let y = p.y;
    let z = p.z;

    let beam_r = 0.92 + (0.52 - 0.92) * ((y - 0.08) / 0.85).clamp(0.0, 1.0);
    let radial = (p.x * p.x + p.z * p.z).sqrt();
    let beam_ring = (1.0 - smoothstep_manual(0.0, 0.14, (radial - beam_r).abs()))
        * (1.0 - smoothstep_manual(0.10, 1.05, y))
        * smoothstep_manual(0.04, 0.14, y);

    let torso_r = 0.28 + 0.14 * (1.0 - smoothstep_manual(0.85, 1.55, y));
    let torso_d = (p.x * p.x + z * z * 1.45).sqrt() - torso_r;
    let torso = (1.0 - smoothstep_manual(-0.08, 0.16, torso_d))
        * smoothstep_manual(0.75, 0.92, y)
        * (1.0 - smoothstep_manual(1.48, 1.66, y));

    let hd_dy = y - 1.72;
    let head_d = (p.x * p.x + hd_dy * hd_dy + z * z).sqrt() - 0.18;
    let head = 1.0 - smoothstep_manual(-0.04, 0.10, head_d);

    let wing_y_center = 1.38 + 0.42 * ((ax - 0.18) * 1.85).clamp(0.0, 1.57).sin();
    let wing_half_h = (0.32 - ax * 0.20).max(0.06);
    let wing = (1.0 - smoothstep_manual(0.0, wing_half_h, (y - wing_y_center).abs()))
        * (1.0 - smoothstep_manual(0.0, 0.15, (z + ax * 0.18).abs()))
        * smoothstep_manual(0.16, 0.28, ax)
        * (1.0 - smoothstep_manual(0.92, 1.12, ax));

    (beam_ring * 0.72 + torso * 0.95 + head * 1.05 + wing * 0.85).clamp(0.0, 1.5)
}

fn eval_foil_card_pedestal(
    u_params: &HoloSummonUniforms,
    ro: Vec3,
    rd: Vec3,
    l_dir: Vec3,
    v_dir: Vec3,
) -> Option<(Vec3, f32)> {
    if rd.y.abs() < 1.0e-6 {
        return None;
    }
    let card_h = 0.08;
    let t = (card_h - ro.y) / rd.y;
    if t <= 0.001 || t > 40.0 {
        return None;
    }
    let p = ro.add(rd.scale(t));
    let half_w = 1.06;
    let half_d = 1.36;
    if p.x.abs() > half_w || p.z.abs() > half_d {
        return None;
    }

    let u = ((p.x / half_w) * 0.5 + 0.5).clamp(0.0, 1.0);
    let v = ((p.z / half_d) * 0.5 + 0.5).clamp(0.0, 1.0);
    let n = card_bevel_normal(u, v, 0.08);
    let ndotv = n.dot(v_dir).clamp(0.04, 1.0);
    let ndotl = n.dot(l_dir).max(0.0);
    let h_dir = safe_normalize(l_dir.add(v_dir), Vec3::new(0.0, 1.0, 0.0));
    let ndoth = n.dot(h_dir).max(0.0);

    let edge = u.min(1.0 - u).min(v.min(1.0 - v));
    let is_well = smoothstep_manual(0.11, 0.145, edge);
    let bevel_rim = 1.0 - smoothstep_manual(0.0, 0.085, edge);

    let rad = (p.x * p.x + p.z * p.z).sqrt();
    let sigil_ring = 1.0 - smoothstep_manual(0.0, 0.065, (rad - 0.68).abs());
    let sigil_inner = 1.0 - smoothstep_manual(0.0, 0.045, (rad - 0.36).abs());
    let sigil = (sigil_ring + sigil_inner * 0.85).clamp(0.0, 1.0);

    let grating = (u * 136.0 + v * 92.0).sin();
    let foil_phase = u_params.hue_shift + ndotv * 1.55 + h_dir.x * 0.80 + grating * 0.08;
    let rainbow = spectral_iridescence(foil_phase);

    let base_art = Vec3::new(0.09, 0.12, 0.24).mix(Vec3::new(0.36, 0.82, 0.98), sigil * 0.85);
    let frame_col = Vec3::new(0.28, 0.24, 0.38).mix(Vec3::new(0.88, 0.72, 0.38), 0.42);
    let albedo = frame_col.mix(base_art, is_well);

    let f0 =
        Vec3::new(0.05, 0.05, 0.05).mix(rainbow, (u_params.foil_intensity * 0.72).clamp(0.0, 1.0));
    let fres = schlick_fresnel_vec3(ndotv, f0);
    let rough = u_params.coat_roughness.clamp(0.06, 0.95);
    let spec = fres.scale(ggx_d(ndoth, rough) * ndotl * 0.26);

    let diffuse = albedo.scale(0.20 + 0.72 * ndotl);
    let sheen = rainbow.scale(
        u_params.foil_intensity.clamp(0.0, 2.0) * (0.14 + 0.34 * is_well) * (0.25 + 0.75 * ndotv),
    );
    let bevel_glint = Vec3::new(0.90, 0.94, 1.0)
        .mix(rainbow, 0.65)
        .scale(bevel_rim * (0.28 + 0.65 * ndotl));
    let rune_emit =
        Vec3::new(0.22, 0.86, 1.0).scale(sigil * 0.75 * u_params.holo_intensity.clamp(0.0, 2.0));

    let col = clamp_rgb_finite(
        diffuse
            .add(spec)
            .add(sheen.scale(0.32))
            .add(bevel_glint.scale(0.40))
            .add(rune_emit),
    );
    Some((col, t))
}

fn shade_dual_layer_hosiery(
    u_params: &HoloSummonUniforms,
    hit: HitCyl,
    l_dir: Vec3,
    v_dir: Vec3,
    w: u32,
) -> (Vec3, bool) {
    let base_n = safe_normalize(Vec3::new(hit.nx, hit.ny, hit.nz), Vec3::new(0.0, 0.0, 1.0));
    let tangent = safe_normalize(
        Vec3::new(0.0, 1.0, -base_n.y / base_n.z.abs().max(0.25)),
        Vec3::new(0.0, 1.0, 0.0),
    );
    let bitangent = safe_normalize(base_n.cross(tangent), Vec3::new(1.0, 0.0, 0.0));
    let h_dir = safe_normalize(l_dir.add(v_dir), Vec3::new(0.0, 0.0, 1.0));

    let phi = base_n.x.atan2(base_n.z);
    let u_tex = (phi / std::f32::consts::TAU + 0.5) * 20.0 + hit.side * 3.0;
    let v_tex = (hit.py - 0.08) * 16.0;

    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
    let p = (u_tex + v_tex) * inv_sqrt2;
    let q = (u_tex - v_tex) * inv_sqrt2;
    let pitch = 1.65;
    let cord_radius = 0.24;
    let dp = lattice_dist(p, pitch);
    let dq = lattice_dist(q, pitch);
    let dist_cord = dp.min(dq) - cord_radius;

    let moire = u_params.moire_filter.clamp(0.0, 1.0);
    let pixel_fw = (20.0 / w.max(1) as f32) * (1.0 + moire * 1.4);
    let half_aa = (0.5 * pixel_fw).max(0.015);
    let mut fishnet_cov = 1.0 - smoothstep_manual(-half_aa, half_aa, dist_cord);
    let cord_frac = ((2.0 * cord_radius) / pitch).clamp(0.0, 1.0);
    let mean_cov = (2.0 * cord_frac - cord_frac * cord_frac).clamp(0.0, 1.0);
    let nyquist_blend = smoothstep_manual(0.28 * pitch, 1.15 * pitch, pixel_fw);
    fishnet_cov =
        (fishnet_cov + (mean_cov - fishnet_cov) * (nyquist_blend * moire)).clamp(0.0, 1.0);

    let knot_dist = (dp * dp + dq * dq).sqrt();
    let knot_bulge = (1.0 - smoothstep_manual(0.0, 0.55, knot_dist)) * (1.0 - nyquist_blend);
    let n = safe_normalize(
        base_n
            .add(tangent.scale(knot_bulge * 0.20))
            .add(bitangent.scale(knot_bulge * 0.16)),
        base_n,
    );

    let ndotv = n.dot(v_dir).abs().clamp(0.04, 1.0);
    let ndotl = n.dot(l_dir).max(0.0);

    let spec_active = fishnet_cov >= u_params.alpha_cutoff.clamp(0.05, 0.95);
    let spec_mask = if spec_active { 1.0_f32 } else { 0.0_f32 };

    let denier = u_params.denier_sheer.max(5.0);
    let sigma = denier * 0.018;
    let optical_path = 1.0 / ndotv.max(0.08);
    let silk_trans = (-sigma * optical_path).exp().clamp(0.0, 1.0);
    let silk_opacity = (1.0 - silk_trans).clamp(0.0, 1.0);
    let fresnel_silk = schlick_fresnel_scalar(ndotv, 0.045);

    let wrap_nl = ((n.dot(l_dir) + 0.45) / 1.45).clamp(0.0, 1.0);
    let sss = (1.0 - ndotv).clamp(0.0, 1.0).powf(2.1);
    let skin_lit = Vec3::new(0.84, 0.62, 0.52)
        .scale(0.28 + 0.72 * wrap_nl)
        .add(Vec3::new(0.95, 0.46, 0.36).scale(sss * 0.24 * (1.0 - 0.5 * silk_opacity)));

    let t_dot_h = tangent.dot(h_dir).clamp(-1.0, 1.0);
    let sin_th = (1.0 - t_dot_h * t_dot_h).max(0.0).sqrt();
    let aniso_exp = 2.0 + 6.0 * u_params.anisotropic_ratio.clamp(0.0, 1.0);
    let silk_sheen = sin_th.max(0.0001).powf(aniso_exp * 0.75) * (0.22 + 1.15 * fresnel_silk);
    let layer1_col = skin_lit.mix(
        Vec3::new(0.18, 0.17, 0.26)
            .scale(0.25 + 0.75 * ndotl)
            .add(Vec3::new(0.68, 0.76, 0.96).scale(silk_sheen * 0.36)),
        (silk_opacity + fresnel_silk * 0.28).clamp(0.0, 1.0),
    );

    let fishnet_sheen =
        sin_th.max(0.0001).powf(aniso_exp) * (0.28 + 1.40 * fresnel_silk) * spec_mask;
    let diff_phase = u_params.hue_shift + t_dot_h * 1.8 + ndotv * 0.8 + p * 0.05;
    let diffraction = spectral_iridescence(diff_phase).scale(fishnet_sheen * 0.42);
    let fishnet_ao = (1.0 - 0.25 * knot_bulge).clamp(0.5, 1.0);
    let fishnet_col = Vec3::new(0.08, 0.07, 0.12)
        .scale((0.22 + 0.78 * ndotl) * fishnet_ao)
        .add(Vec3::new(0.90, 0.88, 0.96).scale(fishnet_sheen * 0.52))
        .add(diffraction);

    let layer_mix = (fishnet_cov * (0.76 + 0.20 * fresnel_silk)).clamp(0.0, 1.0);
    let holo_rim = Vec3::new(0.24, 0.88, 1.0).scale(
        (1.0 - ndotv).clamp(0.0, 1.0).powf(3.0) * 0.55 * u_params.holo_intensity.clamp(0.0, 2.0),
    );
    let final_col = clamp_rgb_finite(layer1_col.mix(fishnet_col, layer_mix).add(holo_rim));
    (final_col, spec_active)
}

/// Pure-Rust deterministic CPU reference matching `scene11_holo_summon.wgsl`.
pub fn render_scene11_cpu_reference(
    uniforms: &HoloSummonUniforms,
) -> Result<(RgbaFrame, Vec<[f32; 4]>), HoloSummonRenderError> {
    uniforms.validate()?;
    let w = uniforms.width;
    let h = uniforms.height;
    let pixel_count = (w as usize) * (h as usize);
    let mut pixels = Vec::with_capacity(pixel_count);
    let mut hdr_buf = Vec::with_capacity(pixel_count);

    let cam_pos = Vec3::new(0.0, 1.28, 3.05);
    let cam_target = Vec3::new(0.0, 0.82, 0.0);
    let forward = safe_normalize(cam_target.sub(cam_pos), Vec3::new(0.0, -0.15, -0.98));
    let right = safe_normalize(
        forward.cross(Vec3::new(0.0, 1.0, 0.0)),
        Vec3::new(1.0, 0.0, 0.0),
    );
    let up = safe_normalize(right.cross(forward), Vec3::new(0.0, 1.0, 0.0));
    let l_dir = safe_normalize(Vec3::new(0.42, 0.68, 0.60), Vec3::new(0.4, 0.7, 0.6));
    let aspect = w as f32 / h as f32;

    let steps = uniforms.march_steps.clamp(4, 48);
    let scan_freq = uniforms.scanline_freq.max(1.0);
    let scan_str = uniforms.scanline_strength.clamp(0.0, 1.0);
    let holo_gain = uniforms.holo_intensity.clamp(0.0, 2.5);

    for py in 0..h {
        let sy = 1.0 - ((py as f32 + 0.5) / h as f32) * 2.0;
        for px in 0..w {
            let sx = ((px as f32 + 0.5) / w as f32) * 2.0 - 1.0;
            let rd = safe_normalize(
                forward
                    .scale(1.62)
                    .add(right.scale(sx * aspect * 0.92))
                    .add(up.scale(sy * 0.92)),
                forward,
            );
            let v_dir = safe_normalize(rd.neg(), Vec3::new(0.0, 0.0, 1.0));

            let mut accum = eval_backdrop(rd, uniforms.hue_shift);
            let mut best_t = 40.0_f32;
            let mut flags = 0_u32;

            // 1. Arena floor plane.
            if rd.y.abs() > 1.0e-6 {
                let t_floor = -cam_pos.y / rd.y;
                if t_floor > 0.001 && t_floor < best_t {
                    let pf = cam_pos.add(rd.scale(t_floor));
                    if pf.x.abs() < 16.0 && pf.z.abs() < 16.0 {
                        let grid = ((pf.x * std::f32::consts::PI).sin()
                            * (pf.z * std::f32::consts::PI).sin())
                        .abs();
                        let dist_fade = (-0.08 * (pf.x * pf.x + pf.z * pf.z)).exp();
                        let floor_col = Vec3::new(0.03, 0.05, 0.09)
                            .add(Vec3::new(0.06, 0.16, 0.28).scale(grid * dist_fade));
                        accum = clamp_rgb_finite(floor_col);
                        best_t = t_floor;
                    }
                }
            }

            // 2. Iridescent foil card pedestal.
            if let Some((card_col, card_t)) =
                eval_foil_card_pedestal(uniforms, cam_pos, rd, l_dir, v_dir)
                && card_t < best_t
            {
                accum = card_col;
                best_t = card_t;
                flags |= FLAG_FOIL_CARD;
            }

            // 3. Dual-layer sheer silk / fishnet hosiery legs.
            let mut h_hit = HitCyl {
                hit: false,
                t: best_t,
                side: 0.0,
                py: 0.0,
                nx: 0.0,
                ny: 0.0,
                nz: 1.0,
            };
            h_hit = test_hosiery_cylinder(cam_pos, rd, -0.26, 0.0, 0.19, 0.08, 0.96, -1.0, h_hit);
            h_hit = test_hosiery_cylinder(cam_pos, rd, 0.26, 0.0, 0.19, 0.08, 0.96, 1.0, h_hit);
            if h_hit.hit {
                let (h_col, spec_active) =
                    shade_dual_layer_hosiery(uniforms, h_hit, l_dir, v_dir, w);
                accum = h_col;
                best_t = h_hit.t;
                if spec_active {
                    flags |= FLAG_HOSIERY_SPEC_ACTIVE;
                } else {
                    flags |= FLAG_HOSIERY_SPEC_MASKED;
                }
            }

            // 4. Volumetric Fresnel / scanline holographic summon silhouette raymarch.
            let t_start = 1.25_f32;
            let t_end = (best_t + 1.85).min(4.95);
            let dt = ((t_end - t_start) / steps as f32).max(0.01);
            let mut holo_trans = 1.0_f32;
            let mut holo_glow = Vec3::new(0.0, 0.0, 0.0);
            let mut holo_accum_d = 0.0_f32;

            for s in 0..steps {
                let t_curr = t_start + (s as f32 + 0.5) * dt;
                let p = cam_pos.add(rd.scale(t_curr));
                if p.y < 0.08 || p.y > 2.25 || p.x.abs() > 1.25 || p.z.abs() > 1.25 {
                    continue;
                }
                let d = holo_silhouette_density(p);
                if d > 0.01 {
                    let eps = 0.04;
                    let gx = holo_silhouette_density(p.add(Vec3::new(eps, 0.0, 0.0))) - d;
                    let gy = holo_silhouette_density(p.add(Vec3::new(0.0, eps, 0.0))) - d;
                    let gz = holo_silhouette_density(p.add(Vec3::new(0.0, 0.0, eps))) - d;
                    let gn = safe_normalize(Vec3::new(-gx, -gy, -gz), Vec3::new(0.0, 0.0, 1.0));
                    let fres = (1.0 - gn.dot(v_dir).abs()).clamp(0.0, 1.0).powf(2.2);

                    let scan = 1.0
                        - scan_str * (0.5 + 0.5 * (p.y * scan_freq + uniforms.phase_time).sin());
                    let height_t = ((p.y - 0.10) / 1.95).clamp(0.0, 1.0);
                    let spec_col = Vec3::new(0.18, 0.85, 1.0).mix(
                        Vec3::new(0.68, 0.36, 1.0)
                            .mix(spectral_iridescence(uniforms.hue_shift + height_t), 0.35),
                        height_t,
                    );

                    let depth_fade = if t_curr <= best_t + 0.05 { 1.0 } else { 0.32 };
                    let emit =
                        spec_col.scale(d * (0.28 + 1.15 * fres) * scan * holo_gain * depth_fade);
                    holo_glow = holo_glow.add(emit.scale(holo_trans * dt * 1.45));
                    holo_trans *= (-d * dt * 0.42 * depth_fade).exp();
                    holo_accum_d += d * dt;
                }
            }

            if holo_accum_d > 0.08 {
                flags |= FLAG_HOLO_SILHOUETTE;
            }

            let hdr = clamp_rgb_finite(
                accum
                    .scale(0.55 + 0.45 * holo_trans)
                    .add(holo_glow)
                    .scale(uniforms.exposure.max(0.05)),
            );
            let mapped = Vec3::new(
                hdr.x / (hdr.x + 1.0),
                hdr.y / (hdr.y + 1.0),
                hdr.z / (hdr.z + 1.0),
            );
            pixels.push([
                to_u8_channel(linear_to_srgb_ch(mapped.x)),
                to_u8_channel(linear_to_srgb_ch(mapped.y)),
                to_u8_channel(linear_to_srgb_ch(mapped.z)),
                255,
            ]);
            hdr_buf.push([hdr.x, hdr.y, hdr.z, flags as f32]);
        }
    }

    Ok((RgbaFrame::new(w, h, pixels)?, hdr_buf))
}

fn allocate_scene11_arena(
    rgba_bytes: u64,
    hdr_bytes: u64,
) -> Result<GpuArenaAllocator, HoloSummonRenderError> {
    let u_sz = align_up_checked(HOLO_SUMMON_UNIFORM_BYTES as u64, ARENA_ALIGNMENT_BYTES).ok_or(
        HoloSummonRenderError::GpuExecution("scene11 uniform size overflow".to_owned()),
    )?;
    let r_sz = align_up_checked(rgba_bytes, ARENA_ALIGNMENT_BYTES).ok_or(
        HoloSummonRenderError::GpuExecution("scene11 rgba size overflow".to_owned()),
    )?;
    let h_sz = align_up_checked(hdr_bytes, ARENA_ALIGNMENT_BYTES).ok_or(
        HoloSummonRenderError::GpuExecution("scene11 hdr size overflow".to_owned()),
    )?;
    let total = u_sz
        .checked_add(r_sz)
        .and_then(|v| v.checked_add(h_sz))
        .ok_or(HoloSummonRenderError::GpuExecution(
            "scene11 arena overflow".to_owned(),
        ))?;
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        8,
    )?)
}

struct HdrCounts {
    nan_count: u64,
    holo_count: u64,
    hosiery_spec_on: u64,
    hosiery_spec_off: u64,
    foil_count: u64,
    mean_luminance: f32,
}

fn inspect_scene11_hdr(hdr: &[[f32; 4]]) -> HdrCounts {
    let mut counts = HdrCounts {
        nan_count: 0,
        holo_count: 0,
        hosiery_spec_on: 0,
        hosiery_spec_off: 0,
        foil_count: 0,
        mean_luminance: 0.0,
    };
    let mut lum_sum = 0.0_f64;
    for px in hdr {
        if !px.iter().all(|c| c.is_finite()) {
            counts.nan_count += 1;
            continue;
        }
        let flags = px[3].round().clamp(0.0, 255.0) as u32;
        if flags & FLAG_HOLO_SILHOUETTE != 0 {
            counts.holo_count += 1;
        }
        if flags & FLAG_HOSIERY_SPEC_ACTIVE != 0 {
            counts.hosiery_spec_on += 1;
        }
        if flags & FLAG_HOSIERY_SPEC_MASKED != 0 {
            counts.hosiery_spec_off += 1;
        }
        if flags & FLAG_FOIL_CARD != 0 {
            counts.foil_count += 1;
        }
        lum_sum += (px[0] * 0.2126 + px[1] * 0.7152 + px[2] * 0.0722) as f64;
    }
    if !hdr.is_empty() {
        counts.mean_luminance = (lum_sum / hdr.len() as f64) as f32;
    }
    counts
}

fn score_scene11(
    uniforms: &HoloSummonUniforms,
    shader_report: &ShaderValidationReport,
    summary: &GpuAdapterSummary,
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
    hdr: &[[f32; 4]],
    leaked_bytes: u64,
) -> Result<Scene11HoloSummonResult, HoloSummonRenderError> {
    let threshold = RenderDiffThreshold {
        min_psnr_db: SCENE11_MIN_PSNR_DB,
        min_ssim: 0.98,
        max_perceptual_err: 0.05,
        max_outlier_pixel_pct: 0.5,
        outlier_channel_delta: 4,
    };
    let diff = compare_frames(
        "scene11_holo_summon_hosiery_foil",
        reference,
        candidate,
        None,
        &threshold,
    )?;
    let counts = inspect_scene11_hdr(hdr);
    let digest = fnv1a_frame_hash(candidate);

    let silk_params = HosieryPreset::Denier15SheerSilk.optical_params();
    let fishnet_params = HosieryPreset::FishnetFine.optical_params();
    let silk_sample = evaluate_hosiery_transmittance(0.85, 1.05, &silk_params);
    let fishnet_sample = evaluate_fishnet_coverage([1.2, 0.8], [1.0, 1.0], 0.08, &fishnet_params);

    let contract = WebGpuContract::canonical();
    let non_flat = candidate
        .pixels
        .first()
        .is_some_and(|first| candidate.pixels.iter().any(|p| p != first));

    let passed = diff.passed
        && diff.metrics.psnr_db >= SCENE11_MIN_PSNR_DB
        && counts.nan_count == 0
        && counts.holo_count > 0
        && counts.hosiery_spec_on > 0
        && counts.hosiery_spec_off > 0
        && counts.foil_count > 0
        && non_flat
        && leaked_bytes == 0
        && contract.required_features.is_empty();

    Ok(Scene11HoloSummonResult {
        scene_name: "scene11_holo_summon_hosiery_foil".to_owned(),
        width: uniforms.width,
        height: uniforms.height,
        march_steps: uniforms.march_steps,
        target_profile: format!("{:?}", TargetProfile::Desktop60Hz),
        offscreen_canonical_size: CANONICAL_CAPTURE_SIZE,
        hosiery_layer_presets: vec![
            format!("{:?}", HosieryPreset::Denier15SheerSilk),
            format!("{:?}", HosieryPreset::FishnetFine),
        ],
        baseline_silk_transmittance: silk_sample.transmittance,
        baseline_fishnet_coverage: fishnet_sample.coverage,
        shader_digest: shader_report.digest,
        uniform_byte_size: HOLO_SUMMON_UNIFORM_BYTES as u32,
        adapter_name: summary.adapter_name.clone(),
        skipped_no_adapter: summary.skipped_no_adapter,
        psnr_db: diff.metrics.psnr_db,
        threshold_psnr_db: SCENE11_MIN_PSNR_DB,
        ssim: diff.metrics.ssim,
        max_channel_delta: diff.metrics.max_channel_delta,
        perceptual_edge_err: diff.metrics.perceptual_edge_err,
        nan_pixel_count: counts.nan_count,
        holo_silhouette_pixel_count: counts.holo_count,
        hosiery_spec_active_pixel_count: counts.hosiery_spec_on,
        hosiery_spec_masked_pixel_count: counts.hosiery_spec_off,
        foil_card_pixel_count: counts.foil_count,
        mean_hdr_luminance: counts.mean_luminance,
        leaked_bytes,
        digest,
        passed,
    })
}

/// Execute Scene 11 on either a live `wgpu 30.0.2` GPU adapter or the graceful CPU fallback.
///
/// Always validates and reflects the WGSL shader through `ef-shader-lab` before creating a
/// `wgpu::ShaderModule` (zero raw unvalidated WGSL).
pub fn run_scene11_holo_summon(
    ctx: &GpuContextHandle,
    uniforms: &HoloSummonUniforms,
) -> Result<(Scene11HoloSummonResult, RgbaFrame), HoloSummonRenderError> {
    uniforms.validate()?;
    let shader_report = validate_scene11_shader()?;
    let pixel_count = validate_capture_dims(uniforms.width, uniforms.height)?;
    let rgba_bytes = (pixel_count * 4) as u64;
    let hdr_bytes = (pixel_count * 16) as u64;

    let (reference, ref_hdr) = render_scene11_cpu_reference(uniforms)?;

    match ctx {
        GpuContextHandle::Fallback(summary) => {
            let mut arena = allocate_scene11_arena(rgba_bytes, hdr_bytes)?;
            arena.begin_frame()?;
            let h_u = arena.alloc(
                HOLO_SUMMON_UNIFORM_BYTES as u64,
                ARENA_ALIGNMENT_BYTES,
                true,
            )?;
            let h_r = arena.alloc(rgba_bytes, ARENA_ALIGNMENT_BYTES, true)?;
            let h_h = arena.alloc(hdr_bytes, ARENA_ALIGNMENT_BYTES, true)?;
            arena.check_conservation()?;
            for handle in [h_h, h_r, h_u] {
                arena.free(handle)?;
            }
            arena.end_frame()?;
            let leaked_bytes = arena.live_bytes();
            if leaked_bytes != 0 {
                return Err(HoloSummonRenderError::ArenaLeak {
                    scene: "scene11_holo_summon_hosiery_foil",
                    leaked_bytes,
                });
            }
            let res = score_scene11(
                uniforms,
                &shader_report,
                summary,
                &reference,
                &reference,
                &ref_hdr,
                leaked_bytes,
            )?;
            Ok((res, reference))
        }
        GpuContextHandle::Live(live) => {
            let mut arena = allocate_scene11_arena(rgba_bytes, hdr_bytes)?;
            arena.begin_frame()?;
            let h_u = arena.alloc(
                HOLO_SUMMON_UNIFORM_BYTES as u64,
                ARENA_ALIGNMENT_BYTES,
                true,
            )?;
            let h_r = arena.alloc(rgba_bytes, ARENA_ALIGNMENT_BYTES, true)?;
            let h_h = arena.alloc(hdr_bytes, ARENA_ALIGNMENT_BYTES, true)?;

            let shader = live
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(SCENE11_SHADER_NAME),
                    source: wgpu::ShaderSource::Wgsl(HOLO_SUMMON_SCENE11_WGSL.into()),
                });
            let bgl = live
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("ef-scene11-bgl"),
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
                                ty: wgpu::BufferBindingType::Storage { read_only: false },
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
            let pl = live
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("ef-scene11-pl"),
                    bind_group_layouts: &[Some(&bgl)],
                    immediate_size: 0,
                });
            let pipeline = live
                .device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("ef-scene11-pipeline"),
                    layout: Some(&pl),
                    module: &shader,
                    entry_point: Some(SCENE11_ENTRY_POINT),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    cache: None,
                });

            let u_buf = live
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ef-scene11-uniform"),
                    contents: &uniforms.to_le_bytes(),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let rgba_buf = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene11-rgba"),
                size: rgba_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let hdr_buf = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene11-hdr"),
                size: hdr_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let rb_rgba = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene11-rb-rgba"),
                size: rgba_bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let rb_hdr = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene11-rb-hdr"),
                size: hdr_bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });

            let bg = live.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ef-scene11-bg"),
                layout: &bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: u_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: rgba_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: hdr_buf.as_entire_binding(),
                    },
                ],
            });

            let (dx, dy, dz) = workgroup_dispatch_2d(uniforms.width, uniforms.height);
            let mut encoder = live
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("ef-scene11-encoder"),
                });
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("scene11_holo_summon_hosiery_foil"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bg, &[]);
                pass.dispatch_workgroups(dx, dy, dz);
            }
            encoder.copy_buffer_to_buffer(&rgba_buf, 0, &rb_rgba, 0, rgba_bytes);
            encoder.copy_buffer_to_buffer(&hdr_buf, 0, &rb_hdr, 0, hdr_bytes);
            live.queue.submit(Some(encoder.finish()));

            let rgba_raw = map_read_buffer(&live.device, &rb_rgba, rgba_bytes as usize)?;
            let hdr_raw = map_read_buffer(&live.device, &rb_hdr, hdr_bytes as usize)?;

            arena.check_conservation()?;
            for handle in [h_h, h_r, h_u] {
                arena.free(handle)?;
            }
            arena.end_frame()?;
            let leaked_bytes = arena.live_bytes();
            if leaked_bytes != 0 {
                return Err(HoloSummonRenderError::ArenaLeak {
                    scene: "scene11_holo_summon_hosiery_foil",
                    leaked_bytes,
                });
            }

            let cand_pixels: Vec<[u8; 4]> = rgba_raw.as_chunks::<4>().0.to_vec();
            let candidate = RgbaFrame::new(uniforms.width, uniforms.height, cand_pixels)?;

            let cand_hdr: Vec<[f32; 4]> = hdr_raw
                .as_chunks::<16>()
                .0
                .iter()
                .map(|c| {
                    [
                        f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                        f32::from_le_bytes([c[4], c[5], c[6], c[7]]),
                        f32::from_le_bytes([c[8], c[9], c[10], c[11]]),
                        f32::from_le_bytes([c[12], c[13], c[14], c[15]]),
                    ]
                })
                .collect();

            let res = score_scene11(
                uniforms,
                &shader_report,
                &live.summary,
                &reference,
                &candidate,
                &cand_hdr,
                leaked_bytes,
            )?;
            Ok((res, candidate))
        }
    }
}
