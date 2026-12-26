//! RTX 4090 Scene 10: 256×256 live compute sheer/fishnet hosiery optics II over a
//! horizontal denier sweep (`10D` sheer → `80D` opaque) with Fresnel transmission,
//! subsurface sheen, thread diffraction lobe, and alpha-masked specular rule.

use ef_cloth_hair_sim::HosieryPreset;
use ef_diff_render::{RenderDiffThreshold, RgbaFrame, compare_frames, fnv1a_frame_hash};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use ef_shader_lab::HOSIERY_FISHNET_OPTICS_II_WGSL;
use ef_solari_lighting::route_hosiery_material;
use serde::{Deserialize, Serialize};
use wgpu::util::DeviceExt;

use crate::error::PathtraceTabletopError;
use crate::gpu_ctx::{
    ARENA_ALIGNMENT_BYTES, GpuAdapterSummary, GpuContextHandle, map_read_buffer,
    validate_capture_dims, workgroup_dispatch_2d,
};

/// Canonical square capture size for Scene 10.
pub const SCENE10_DEFAULT_SIZE: u32 = 256;

/// WGSL compute entry point name for Scene 10.
pub const SCENE10_ENTRY_POINT: &str = "cs_hosiery_fishnet_optics_ii";

/// Byte size of `HosieryOpticsIIUniforms` (64 bytes, 16-byte aligned).
pub const HOSIERY_II_UNIFORM_BYTES: usize = 64;

/// Minimum required PSNR (dB) versus the pure-Rust CPU hosiery optics II reference.
pub const SCENE10_MIN_PSNR_DB: f32 = 40.0;

/// Host mirror of `HosieryOpticsIIUniforms` matching the WGSL ABI byte-for-byte.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HosieryOpticsIIUniforms {
    pub width: u32,
    pub height: u32,
    pub denier_min: f32,
    pub denier_max: f32,
    pub anisotropic_ratio: f32,
    pub moire_filter_strength: f32,
    pub fresnel_f0: f32,
    pub alpha_cutoff: f32,
    pub lattice_pitch_mm: f32,
    pub cord_radius_mm: f32,
    pub subsurface_strength: f32,
    pub diffraction_strength: f32,
    pub light_x: f32,
    pub light_y: f32,
    pub light_z: f32,
    pub exposure: f32,
}

impl HosieryOpticsIIUniforms {
    /// Canonical Scene 10 uniform configuration sweeping `10D` sheer to `80D` opaque.
    #[must_use]
    pub const fn canonical(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            denier_min: 10.0,
            denier_max: 80.0,
            anisotropic_ratio: 0.78,
            moire_filter_strength: 0.55,
            fresnel_f0: 0.045,
            alpha_cutoff: 0.35,
            lattice_pitch_mm: 2.25,
            cord_radius_mm: 0.32,
            subsurface_strength: 0.82,
            diffraction_strength: 0.90,
            light_x: 0.38,
            light_y: 0.42,
            light_z: 0.82,
            exposure: 1.18,
        }
    }

    /// Validate all uniform bounds and reject non-finite values.
    pub fn validate(&self) -> Result<(), PathtraceTabletopError> {
        let _ = validate_capture_dims(self.width, self.height)?;
        for (name, val) in [
            ("denier_min", self.denier_min),
            ("denier_max", self.denier_max),
            ("anisotropic_ratio", self.anisotropic_ratio),
            ("moire_filter_strength", self.moire_filter_strength),
            ("fresnel_f0", self.fresnel_f0),
            ("alpha_cutoff", self.alpha_cutoff),
            ("lattice_pitch_mm", self.lattice_pitch_mm),
            ("cord_radius_mm", self.cord_radius_mm),
            ("subsurface_strength", self.subsurface_strength),
            ("diffraction_strength", self.diffraction_strength),
            ("light_x", self.light_x),
            ("light_y", self.light_y),
            ("light_z", self.light_z),
            ("exposure", self.exposure),
        ] {
            if !val.is_finite() {
                return Err(PathtraceTabletopError::InvalidUniform {
                    name,
                    reason: "must be finite",
                });
            }
        }
        if self.denier_min < 5.0 || self.denier_max < self.denier_min {
            return Err(PathtraceTabletopError::InvalidUniform {
                name: "denier_max",
                reason: "must satisfy 5.0 <= denier_min <= denier_max",
            });
        }
        Ok(())
    }

    /// Encode into exact 64-byte little-endian WGSL layout.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; HOSIERY_II_UNIFORM_BYTES] {
        let mut out = [0_u8; HOSIERY_II_UNIFORM_BYTES];
        out[0..4].copy_from_slice(&self.width.to_le_bytes());
        out[4..8].copy_from_slice(&self.height.to_le_bytes());
        out[8..12].copy_from_slice(&self.denier_min.to_le_bytes());
        out[12..16].copy_from_slice(&self.denier_max.to_le_bytes());
        out[16..20].copy_from_slice(&self.anisotropic_ratio.to_le_bytes());
        out[20..24].copy_from_slice(&self.moire_filter_strength.to_le_bytes());
        out[24..28].copy_from_slice(&self.fresnel_f0.to_le_bytes());
        out[28..32].copy_from_slice(&self.alpha_cutoff.to_le_bytes());
        out[32..36].copy_from_slice(&self.lattice_pitch_mm.to_le_bytes());
        out[36..40].copy_from_slice(&self.cord_radius_mm.to_le_bytes());
        out[40..44].copy_from_slice(&self.subsurface_strength.to_le_bytes());
        out[44..48].copy_from_slice(&self.diffraction_strength.to_le_bytes());
        out[48..52].copy_from_slice(&self.light_x.to_le_bytes());
        out[52..56].copy_from_slice(&self.light_y.to_le_bytes());
        out[56..60].copy_from_slice(&self.light_z.to_le_bytes());
        out[60..64].copy_from_slice(&self.exposure.to_le_bytes());
        out
    }
}

/// Verification result emitted by RTX 4090 Scene 10.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene10HosieryIIResult {
    /// Logical scene identifier.
    pub scene_name: String,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Start of horizontal denier sweep.
    pub denier_min: f32,
    /// End of horizontal denier sweep.
    pub denier_max: f32,
    /// Canonical preset name from `ef-cloth-hair-sim`.
    pub preset_label: String,
    /// Whether Solari PSR routed sheer/fishnet hosiery with alpha-masked specular rule.
    pub solari_hosiery_psr_routed: bool,
    /// Adapter summary label.
    pub adapter_name: String,
    /// `true` when executed via the graceful `skipped_no_adapter` CPU fallback.
    pub skipped_no_adapter: bool,
    /// Peak signal-to-noise ratio (dB) versus the CPU reference renderer.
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
    /// Count of pixels where the fabric specular lobe was enabled (`hdr.w > 0.5`).
    pub spec_active_pixel_count: u64,
    /// Count of perforated pixels where the alpha-masked specular rule suppressed fabric specular.
    pub spec_masked_out_pixel_count: u64,
    /// Mean HDR luminance on the sheer (left) edge of band 0.
    pub sheer_edge_luminance: f32,
    /// Mean HDR luminance on the dense (right) edge of band 0.
    pub opaque_edge_luminance: f32,
    /// Live staging arena bytes remaining after free & `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest of the RGBA8 output frame.
    pub digest: u64,
    /// `true` when parity, finiteness, alpha-masking, non-triviality, and zero-leak gates passed.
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
    fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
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
        safe_finite(c.x, 0.0).clamp(0.0, 16.0),
        safe_finite(c.y, 0.0).clamp(0.0, 16.0),
        safe_finite(c.z, 0.0).clamp(0.0, 16.0),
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

fn spectral_diffraction(phase: f32) -> Vec3 {
    let tau = std::f32::consts::TAU;
    Vec3::new(
        (0.5 + 0.5 * (tau * phase).cos()).clamp(0.0, 1.0),
        (0.5 + 0.5 * (tau * (phase + 0.333_333_3)).cos()).clamp(0.0, 1.0),
        (0.5 + 0.5 * (tau * (phase + 0.666_666_7)).cos()).clamp(0.0, 1.0),
    )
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

/// Pure-Rust deterministic CPU reference matching `hosiery_fishnet_optics_ii.wgsl`.
pub fn render_scene10_cpu_reference(
    uniforms: &HosieryOpticsIIUniforms,
) -> Result<(RgbaFrame, Vec<[f32; 4]>), PathtraceTabletopError> {
    uniforms.validate()?;
    let w = uniforms.width;
    let h = uniforms.height;
    let pixel_count = (w as usize) * (h as usize);
    let mut pixels = Vec::with_capacity(pixel_count);
    let mut hdr_buf = Vec::with_capacity(pixel_count);

    let v_dir = Vec3::new(0.0, 0.0, 1.0);
    let l_dir = safe_normalize(
        Vec3::new(uniforms.light_x, uniforms.light_y, uniforms.light_z),
        Vec3::new(0.35, 0.45, 0.82),
    );
    let h_dir = safe_normalize(l_dir.add(v_dir), Vec3::new(0.0, 0.0, 1.0));
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;

    for py in 0..h {
        let v = (py as f32 + 0.5) / h as f32;
        let band = ((v * 4.0).floor() as u32).min(3);
        let band_v = v * 4.0 - (v * 4.0).floor();
        let cyl_x = (band_v - 0.5) * 1.85;

        for px in 0..w {
            let u = (px as f32 + 0.5) / w as f32;
            let d_min = uniforms.denier_min.max(5.0);
            let d_max = uniforms.denier_max.max(d_min);
            let denier = d_min + (d_max - d_min) * u;

            let cyl_y = (u - 0.5) * 0.45;
            let nz = (1.0 - (cyl_x * cyl_x * 0.55 + cyl_y * cyl_y * 0.25).min(0.92))
                .max(0.08)
                .sqrt();
            let base_n = safe_normalize(
                Vec3::new(cyl_y * 0.65, cyl_x * 0.85, nz),
                Vec3::new(0.0, 0.0, 1.0),
            );
            let tangent = safe_normalize(
                Vec3::new(1.0, 0.0, -base_n.x / base_n.z.max(0.2)),
                Vec3::new(1.0, 0.0, 0.0),
            );
            let bitangent = safe_normalize(base_n.cross(tangent), Vec3::new(0.0, 1.0, 0.0));

            let pitch = uniforms.lattice_pitch_mm.max(0.25);
            let radius = uniforms.cord_radius_mm.clamp(0.03, 0.44 * pitch);
            let uv_x = u * 38.0;
            let uv_y = band_v * 14.0;
            let p = (uv_x + uv_y) * inv_sqrt2;
            let q = (uv_x - uv_y) * inv_sqrt2;
            let dp = lattice_dist(p, pitch);
            let dq = lattice_dist(q, pitch);
            let dist_cord = dp.min(dq) - radius;

            let moire = uniforms.moire_filter_strength.clamp(0.0, 1.0);
            let pixel_fw = (38.0 / w as f32) * (1.0 + moire * 1.5);
            let half_aa = (0.5 * pixel_fw).max(0.015);
            let mut mesh_cov = 1.0 - smoothstep_manual(-half_aa, half_aa, dist_cord);
            let cord_frac = ((2.0 * radius) / pitch).clamp(0.0, 1.0);
            let mean_cov = (2.0 * cord_frac - cord_frac * cord_frac).clamp(0.0, 1.0);
            let nyquist_blend = smoothstep_manual(0.28 * pitch, 1.15 * pitch, pixel_fw);
            mesh_cov = (mesh_cov + (mean_cov - mesh_cov) * (nyquist_blend * moire)).clamp(0.0, 1.0);

            let knot_dist = (dp * dp + dq * dq).sqrt();
            let knot_bulge = (1.0 - smoothstep_manual(0.0, (radius * 2.4).max(0.16), knot_dist))
                * (1.0 - nyquist_blend);

            let (coverage, active_bulge) = if band == 0 {
                (1.0_f32, 0.0_f32)
            } else if band == 1 {
                (mesh_cov, knot_bulge)
            } else if band == 2 {
                let scallop = 0.52
                    + 0.48
                        * (p * std::f32::consts::PI / pitch).cos()
                        * (q * std::f32::consts::PI / pitch).cos();
                (
                    (mesh_cov * 0.78 + scallop * 0.32).clamp(0.0, 1.0),
                    knot_bulge * 0.85,
                )
            } else {
                let cuff = smoothstep_manual(0.18, 0.82, band_v);
                (
                    mesh_cov + (1.0 - mesh_cov) * cuff,
                    knot_bulge * (1.0 - cuff),
                )
            };

            let n = safe_normalize(
                base_n
                    .add(tangent.scale(active_bulge * 0.22))
                    .add(bitangent.scale(active_bulge * 0.18)),
                base_n,
            );
            let ndotv = n.dot(v_dir).abs().clamp(0.04, 1.0);
            let ndotl = n.dot(l_dir).max(0.0);

            let spec_mask = if coverage >= uniforms.alpha_cutoff.clamp(0.05, 0.95) {
                1.0_f32
            } else {
                0.0_f32
            };

            let sigma = denier * 0.017;
            let optical_path = 1.0 / ndotv.max(0.08);
            let transmittance = (-sigma * optical_path).exp().clamp(0.0, 1.0);
            let fiber_opacity = ((1.0 - transmittance) * coverage).clamp(0.0, 1.0);

            let f0 = uniforms.fresnel_f0.clamp(0.01, 0.16);
            let fresnel = f0 + (1.0 - f0) * (1.0 - ndotv).clamp(0.0, 1.0).powf(5.0);

            let wrap_nl = ((n.dot(l_dir) + 0.45) / 1.45).clamp(0.0, 1.0);
            let sss_term = (1.0 - ndotv).clamp(0.0, 1.0).powf(2.2)
                * uniforms.subsurface_strength.clamp(0.0, 1.5);
            let skin_base = Vec3::new(0.84, 0.61, 0.50);
            let skin_lit = skin_base.scale(0.26 + 0.74 * wrap_nl).add(
                Vec3::new(0.92, 0.42, 0.32).scale(sss_term * 0.24 * (1.0 - 0.55 * fiber_opacity)),
            );

            let t_dot_h = tangent.dot(h_dir).clamp(-1.0, 1.0);
            let sin_th = (1.0 - t_dot_h * t_dot_h).max(0.0).sqrt();
            let aniso_exp = 1.8 + 6.5 * uniforms.anisotropic_ratio.clamp(0.0, 1.0);
            let aniso_sheen =
                sin_th.max(0.0001).powf(aniso_exp) * (0.25 + 1.45 * fresnel) * spec_mask;

            let diff_phase = tangent.dot(h_dir) * 1.9 + ndotv * 0.85 + p * 0.04;
            let diff_scale =
                if band == 2 { 1.0 } else { 0.28 } * uniforms.diffraction_strength.clamp(0.0, 1.5);
            let diffraction_rgb =
                spectral_diffraction(diff_phase).scale(aniso_sheen * diff_scale * 0.55);

            let fabric_tint = if band == 2 {
                Vec3::new(0.14, 0.10, 0.16)
            } else {
                Vec3::new(0.09, 0.08, 0.11)
            };
            let fabric_ao = (1.0 - 0.24 * active_bulge).clamp(0.5, 1.0);
            let fabric_lit = fabric_tint
                .scale((0.22 + 0.78 * ndotl) * fabric_ao)
                .add(Vec3::new(0.88, 0.86, 0.92).scale(aniso_sheen * 0.48))
                .add(diffraction_rgb);

            let blend_w = (fiber_opacity + fresnel * coverage * 0.22).clamp(0.0, 1.0);
            let seam_line = smoothstep_manual(0.03, 0.0, band_v.min(1.0 - band_v));
            let mut hdr = skin_lit.mix(fabric_lit, blend_w);
            hdr = hdr.mix(Vec3::new(0.03, 0.03, 0.04), seam_line * 0.75);
            hdr = clamp_rgb_finite(hdr.scale(uniforms.exposure.max(0.05)));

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
            hdr_buf.push([hdr.x, hdr.y, hdr.z, spec_mask]);
        }
    }

    Ok((RgbaFrame::new(w, h, pixels)?, hdr_buf))
}

fn allocate_scene10_arena(
    rgba_bytes: u64,
    hdr_bytes: u64,
) -> Result<GpuArenaAllocator, PathtraceTabletopError> {
    let u_sz = align_up_checked(HOSIERY_II_UNIFORM_BYTES as u64, ARENA_ALIGNMENT_BYTES).ok_or(
        PathtraceTabletopError::GpuExecution("scene10 uniform size overflow".to_owned()),
    )?;
    let r_sz = align_up_checked(rgba_bytes, ARENA_ALIGNMENT_BYTES).ok_or(
        PathtraceTabletopError::GpuExecution("scene10 rgba size overflow".to_owned()),
    )?;
    let h_sz = align_up_checked(hdr_bytes, ARENA_ALIGNMENT_BYTES).ok_or(
        PathtraceTabletopError::GpuExecution("scene10 hdr size overflow".to_owned()),
    )?;
    let total = u_sz
        .checked_add(r_sz)
        .and_then(|v| v.checked_add(h_sz))
        .ok_or(PathtraceTabletopError::GpuExecution(
            "scene10 arena overflow".to_owned(),
        ))?;
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        8,
    )?)
}

fn inspect_hosiery_hdr(width: u32, height: u32, hdr: &[[f32; 4]]) -> (u64, u64, u64, f32, f32) {
    let mut nan_count = 0_u64;
    let mut spec_on = 0_u64;
    let mut spec_off = 0_u64;
    let mut sheer_sum = 0.0_f64;
    let mut sheer_n = 0_u64;
    let mut opaque_sum = 0.0_f64;
    let mut opaque_n = 0_u64;

    let band0_mid_lo = height / 16;
    let band0_mid_hi = (height * 3) / 16;
    let left_edge = (width / 8).max(1);
    let right_edge = width.saturating_sub(left_edge);

    for (idx, px) in hdr.iter().enumerate() {
        if !px.iter().all(|c| c.is_finite()) {
            nan_count += 1;
            continue;
        }
        if px[3] > 0.5 {
            spec_on += 1;
        } else {
            spec_off += 1;
        }
        let y = (idx as u32) / width;
        let x = (idx as u32) % width;
        if y >= band0_mid_lo && y < band0_mid_hi {
            let lum = (px[0] * 0.2126 + px[1] * 0.7152 + px[2] * 0.0722) as f64;
            if x < left_edge {
                sheer_sum += lum;
                sheer_n += 1;
            } else if x >= right_edge {
                opaque_sum += lum;
                opaque_n += 1;
            }
        }
    }

    let sheer_lum = if sheer_n > 0 {
        (sheer_sum / sheer_n as f64) as f32
    } else {
        0.0
    };
    let opaque_lum = if opaque_n > 0 {
        (opaque_sum / opaque_n as f64) as f32
    } else {
        0.0
    };
    (nan_count, spec_on, spec_off, sheer_lum, opaque_lum)
}

#[allow(clippy::too_many_arguments)]
fn score_scene10(
    uniforms: &HosieryOpticsIIUniforms,
    summary: &GpuAdapterSummary,
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
    hdr: &[[f32; 4]],
    leaked_bytes: u64,
) -> Result<Scene10HosieryIIResult, PathtraceTabletopError> {
    let threshold = RenderDiffThreshold {
        min_psnr_db: SCENE10_MIN_PSNR_DB,
        min_ssim: 0.98,
        max_perceptual_err: 0.05,
        max_outlier_pixel_pct: 0.5,
        outlier_channel_delta: 4,
    };
    let diff = compare_frames(
        "scene10_hosiery_fishnet_optics_ii",
        reference,
        candidate,
        None,
        &threshold,
    )?;
    let (nan_pixel_count, spec_on, spec_off, sheer_lum, opaque_lum) =
        inspect_hosiery_hdr(uniforms.width, uniforms.height, hdr);
    let digest = fnv1a_frame_hash(candidate);
    let psr_rule = route_hosiery_material(HosieryPreset::FishnetFine, 0.72, 1.15);
    let solari_hosiery_psr_routed =
        psr_rule.is_ok_and(|r| r.allow_specular_psr && r.requires_any_hit_shader);
    let non_flat = candidate
        .pixels
        .first()
        .is_some_and(|first| candidate.pixels.iter().any(|p| p != first));
    let passed = diff.passed
        && diff.metrics.psnr_db >= SCENE10_MIN_PSNR_DB
        && nan_pixel_count == 0
        && spec_on > 0
        && spec_off > 0
        && sheer_lum > opaque_lum
        && non_flat
        && leaked_bytes == 0;

    Ok(Scene10HosieryIIResult {
        scene_name: "scene10_hosiery_fishnet_optics_ii".to_owned(),
        width: uniforms.width,
        height: uniforms.height,
        denier_min: uniforms.denier_min,
        denier_max: uniforms.denier_max,
        preset_label: format!("{:?}", HosieryPreset::FishnetFine),
        solari_hosiery_psr_routed,
        adapter_name: summary.adapter_name.clone(),
        skipped_no_adapter: summary.skipped_no_adapter,
        psnr_db: diff.metrics.psnr_db,
        threshold_psnr_db: SCENE10_MIN_PSNR_DB,
        ssim: diff.metrics.ssim,
        max_channel_delta: diff.metrics.max_channel_delta,
        perceptual_edge_err: diff.metrics.perceptual_edge_err,
        nan_pixel_count,
        spec_active_pixel_count: spec_on,
        spec_masked_out_pixel_count: spec_off,
        sheer_edge_luminance: sheer_lum,
        opaque_edge_luminance: opaque_lum,
        leaked_bytes,
        digest,
        passed,
    })
}

/// Execute Scene 10 on either a live `wgpu 30.0.2` GPU adapter or the graceful CPU fallback.
pub fn run_scene10_hosiery_ii(
    ctx: &GpuContextHandle,
    uniforms: &HosieryOpticsIIUniforms,
) -> Result<(Scene10HosieryIIResult, RgbaFrame), PathtraceTabletopError> {
    uniforms.validate()?;
    let pixel_count = validate_capture_dims(uniforms.width, uniforms.height)?;
    let rgba_bytes = (pixel_count * 4) as u64;
    let hdr_bytes = (pixel_count * 16) as u64;

    let (reference, ref_hdr) = render_scene10_cpu_reference(uniforms)?;

    match ctx {
        GpuContextHandle::Fallback(summary) => {
            let mut arena = allocate_scene10_arena(rgba_bytes, hdr_bytes)?;
            arena.begin_frame()?;
            let h_u = arena.alloc(HOSIERY_II_UNIFORM_BYTES as u64, ARENA_ALIGNMENT_BYTES, true)?;
            let h_r = arena.alloc(rgba_bytes, ARENA_ALIGNMENT_BYTES, true)?;
            let h_h = arena.alloc(hdr_bytes, ARENA_ALIGNMENT_BYTES, true)?;
            arena.check_conservation()?;
            for handle in [h_h, h_r, h_u] {
                arena.free(handle)?;
            }
            arena.end_frame()?;
            let leaked_bytes = arena.live_bytes();
            if leaked_bytes != 0 {
                return Err(PathtraceTabletopError::ArenaLeak {
                    scene: "scene10_hosiery_fishnet_optics_ii",
                    leaked_bytes,
                });
            }
            let res = score_scene10(
                uniforms,
                summary,
                &reference,
                &reference,
                &ref_hdr,
                leaked_bytes,
            )?;
            Ok((res, reference))
        }
        GpuContextHandle::Live(live) => {
            let mut arena = allocate_scene10_arena(rgba_bytes, hdr_bytes)?;
            arena.begin_frame()?;
            let h_u = arena.alloc(HOSIERY_II_UNIFORM_BYTES as u64, ARENA_ALIGNMENT_BYTES, true)?;
            let h_r = arena.alloc(rgba_bytes, ARENA_ALIGNMENT_BYTES, true)?;
            let h_h = arena.alloc(hdr_bytes, ARENA_ALIGNMENT_BYTES, true)?;

            let shader = live
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("hosiery_fishnet_optics_ii"),
                    source: wgpu::ShaderSource::Wgsl(HOSIERY_FISHNET_OPTICS_II_WGSL.into()),
                });
            let bgl = live
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("ef-scene10-bgl"),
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
                    label: Some("ef-scene10-pl"),
                    bind_group_layouts: &[Some(&bgl)],
                    immediate_size: 0,
                });
            let pipeline = live
                .device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("ef-scene10-pipeline"),
                    layout: Some(&pl),
                    module: &shader,
                    entry_point: Some(SCENE10_ENTRY_POINT),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    cache: None,
                });

            let u_buf = live
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ef-scene10-uniform"),
                    contents: &uniforms.to_le_bytes(),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let rgba_buf = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene10-rgba"),
                size: rgba_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let hdr_buf = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene10-hdr"),
                size: hdr_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let rb_rgba = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene10-rb-rgba"),
                size: rgba_bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let rb_hdr = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene10-rb-hdr"),
                size: hdr_bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });

            let bg = live.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ef-scene10-bg"),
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
                    label: Some("ef-scene10-encoder"),
                });
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("scene10_hosiery_fishnet_optics_ii"),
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
                return Err(PathtraceTabletopError::ArenaLeak {
                    scene: "scene10_hosiery_fishnet_optics_ii",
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

            let res = score_scene10(
                uniforms,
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
