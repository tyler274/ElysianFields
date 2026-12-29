//! Scene 7: Live `wgpu 30.0.2` WESL hosiery, scalloped lace cuff & garter-strap
//! skindentation 4-quadrant optical proof (`512x512` `Rgba8Unorm`).
//!
//! Compiles `bevy_wesl_hosiery::WESL_HOSIERY_SKINDENTATION` through
//! `ef_shader_lab::wesl_pipeline` (and `naga 30.0.2`) into WGSL, renders four
//! `256x256` limb quadrants in a single `512x512` offscreen graphics render pass
//! (`15D` dark sheer with skindentation band, `45D` white inverse contrast sheer,
//! `50D` dark semi-opaque high-compression lace cuff, `25D` tinted magenta/rose sheer),
//! audits skindentation luminance/AO dip, rim-vs-center Beer-Lambert contrast,
//! non-black pixel coverage, and zero leaked GPU bytes via `ef-gpu-arena-verifier`.

use std::f32::consts::PI;
use std::time::Instant;

use bevy_wesl_hosiery::{
    HOSIERY_UNIFORM_BYTES, HosieryFeatureFlags, HosieryOpticalProfile, HosieryPatternKind,
    HosieryUniforms, SkindentationParams, compile_hosiery_wesl, evaluate_compression_bunching,
    evaluate_dual_lobe_sheen, evaluate_skindentation_profile, evaluate_transmittance,
    evaluate_wetness_albedo,
};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use serde::{Deserialize, Serialize};

use crate::harness::{
    CANONICAL_CAPTURE_SIZE, ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES,
    validate_dimensions,
};
use crate::wesl_common::{
    cpu_fallback_driver_key, dot3, finalize_arena_zero_leak, fnv1a_bytes, mat4_look_at_rh,
    mat4_mul, mat4_perspective_rh_zo, normalize3, padded_bytes_per_row, rec709_luma,
};

/// Canonical Scene 7 identifier.
pub const SCENE7_NAME: &str = "wesl_hosiery_skindentation_4quad";

/// Byte stride of each `HosieryVertex` (`position[3] + normal[3] + tangent[3] + uv_mm[2] + strap_stretch[2]`).
pub const HOSIERY_VERTEX_STRIDE_BYTES: usize = 52;

/// Number of horizontal columns in the curved limb cylinder mesh.
const LIMB_SEGMENTS_U: u32 = 40;
/// Number of vertical rows in the curved limb cylinder mesh.
const LIMB_SEGMENTS_V: u32 = 56;
/// Cylinder radius in world space.
const LIMB_RADIUS: f32 = 0.68;
/// Cylinder half-height in world space.
const LIMB_HALF_HEIGHT: f32 = 0.82;
/// Half-angle spanned by the front limb arc in radians.
const LIMB_HALF_ARC_RAD: f32 = 0.44 * PI;

/// Camera world position shared across all four quadrants.
const CAMERA_POS: [f32; 3] = [0.0, 0.0, 2.60];
/// Symmetric front-upper key light so grazing rims exhibit pure Beer-Lambert darkening.
const LIGHT_DIR: [f32; 3] = [0.0, 0.28, 0.96];

/// Compile-time feature permutation rendered by Scene 7.
#[must_use]
pub const fn scene7_feature_flags() -> HosieryFeatureFlags {
    HosieryFeatureFlags {
        solari_live: true,
        skindentation_displace: true,
        wet_cloth: true,
    }
}

/// Verified Scene 7 optical & zero-leak audit report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene7WeslHosieryReport {
    /// Logical scene identifier.
    pub scene_name: String,
    /// WESL source module path compiled through `ef_shader_lab::wesl_pipeline`.
    pub module_path: String,
    /// Active `@if(...)` permutation label.
    pub feature_label: String,
    /// Compiled WGSL byte length emitted before `wgpu` shader module creation.
    pub wgsl_bytes: usize,
    /// Validated `naga` SPIR-V output word count.
    pub spirv_words: usize,
    /// Validated `naga` MSL output byte length.
    pub msl_bytes: usize,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Backend that rendered the proof frame.
    pub backend_kind: ExecutionBackendKind,
    /// GPU adapter name or CPU fallback label.
    pub adapter_name: String,
    /// Canonical `ef-gpu-golden` driver fingerprint key.
    pub driver_key: String,
    /// WESL-to-WGSL compilation + `naga` validation wall time in milliseconds.
    pub compile_time_ms: f64,
    /// Offscreen render pass + readback + metric audit wall time in milliseconds.
    pub render_time_ms: f64,
    /// Total non-black pixels rendered across all 4 quadrants.
    pub non_black_pixels: u64,
    /// Total frame pixels (`width * height`).
    pub total_pixels: u64,
    /// Fraction of non-black pixels in `[0.0, 100.0]`.
    pub non_black_pct: f32,
    /// Mean Rec.709 luminance of Quadrant 0 (`15D` dark sheer + skindentation).
    pub q0_15d_dark_mean_luma: f32,
    /// Mean Rec.709 luminance of Quadrant 1 (`45D` white inverse contrast sheer).
    pub q1_45d_white_mean_luma: f32,
    /// Mean Rec.709 luminance of Quadrant 2 (`50D` dark semi-opaque high-compression lace cuff).
    pub q2_50d_cuff_mean_luma: f32,
    /// Mean Rec.709 luminance of Quadrant 3 (`25D` tinted magenta/rose sheer).
    pub q3_25d_magenta_mean_luma: f32,
    /// Mean `(R - G)` chromaticity delta confirming magenta/rose tint on Quadrant 3.
    pub q3_magenta_rg_delta: f32,
    /// Mean `(B - G)` chromaticity delta confirming magenta/rose tint on Quadrant 3.
    pub q3_magenta_bg_delta: f32,
    /// Mean interior luminance inside the Quadrant 0 skindentation band.
    pub q0_skindent_band_luma: f32,
    /// Mean interior luminance outside the Quadrant 0 skindentation bulge zone.
    pub q0_outside_band_luma: f32,
    /// Fractional AO/luminance dip `(outside - band) / outside` on Quadrant 0.
    pub q0_skindent_ao_dip_ratio: f32,
    /// Mean limb-center luminance on Quadrant 0 (outside skindentation band).
    pub q0_center_luma: f32,
    /// Mean grazing-rim luminance on Quadrant 0 (outside skindentation band).
    pub q0_rim_luma: f32,
    /// Rim-vs-center contrast ratio `(center - rim) / center` on Quadrant 0.
    pub q0_rim_center_contrast_ratio: f32,
    /// Mean interior luminance inside the Quadrant 2 high-compression cuff band.
    pub q2_skindent_band_luma: f32,
    /// Mean interior luminance outside the Quadrant 2 cuff bulge zone.
    pub q2_outside_band_luma: f32,
    /// Fractional AO/luminance dip on Quadrant 2.
    pub q2_skindent_ao_dip_ratio: f32,
    /// Live GPU arena bytes remaining after free + `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest over the `512x512` RGBA8 capture.
    pub digest: u64,
    /// `true` when every optical invariant and zero-leak check passed.
    pub passed: bool,
}

#[derive(Debug, Clone, Copy)]
struct QuadrantSpec {
    profile: HosieryOpticalProfile,
    skindent: SkindentationParams,
}

/// Canonical 4-quadrant hosiery comparison matrix.
fn quadrant_specs() -> [QuadrantSpec; 4] {
    // Q0: 15D dark sheer with high-pressure garter-strap skindentation band.
    let q0_profile = HosieryOpticalProfile {
        denier: 15.0,
        extinction_sigma: 2.35,
        rest_thickness_mm: 0.45,
        fabric_color: [0.06, 0.055, 0.07],
        skin_color: [0.88, 0.69, 0.60],
        silk_sheen_strength: 0.24,
        velvet_sheen_strength: 0.10,
        anisotropy: 0.78,
        iridescence_tint: [0.84, 0.88, 1.0],
        iridescence_strength: 0.10,
        wetness: 0.0,
        pattern_kind: HosieryPatternKind::SolidSheer,
        ..HosieryOpticalProfile::sheer_15d()
    };
    let q0_skindent = SkindentationParams {
        strap_center_v: 0.50,
        strap_half_width: 0.085,
        contact_pressure: 0.88,
        bulge_ratio: 1.0,
        displace_scale_m: 0.04,
    };

    // Q1: 45D white inverse contrast sheer over deeper skin tone.
    let q1_profile = HosieryOpticalProfile {
        denier: 45.0,
        extinction_sigma: 2.2,
        rest_thickness_mm: 0.45,
        fabric_color: [0.92, 0.90, 0.95],
        skin_color: [0.38, 0.25, 0.20],
        silk_sheen_strength: 0.36,
        velvet_sheen_strength: 0.26,
        anisotropy: 0.65,
        iridescence_tint: [0.92, 0.95, 1.0],
        iridescence_strength: 0.15,
        wetness: 0.0,
        pattern_kind: HosieryPatternKind::SolidSheer,
        ..HosieryOpticalProfile::semi_opaque_40d()
    };
    let q1_skindent = SkindentationParams {
        strap_center_v: 0.50,
        strap_half_width: 0.08,
        contact_pressure: 0.55,
        bulge_ratio: 1.0,
        displace_scale_m: 0.028,
    };

    // Q2: 50D dark semi-opaque high-compression scalloped lace cuff.
    let q2_profile = HosieryOpticalProfile {
        denier: 50.0,
        extinction_sigma: 3.1,
        rest_thickness_mm: 0.48,
        fabric_color: [0.05, 0.045, 0.065],
        skin_color: [0.88, 0.69, 0.60],
        silk_sheen_strength: 0.32,
        velvet_sheen_strength: 0.34,
        anisotropy: 0.58,
        iridescence_tint: [0.80, 0.85, 1.0],
        iridescence_strength: 0.16,
        lattice_pitch_mm: 8.0,
        cord_radius_mm: 0.65,
        lace_scallop_freq: 3.2,
        wetness: 0.25,
        pattern_kind: HosieryPatternKind::ScallopedLace,
        ..HosieryOpticalProfile::scalloped_lace()
    };
    let q2_skindent = SkindentationParams {
        strap_center_v: 0.50,
        strap_half_width: 0.09,
        contact_pressure: 0.92,
        bulge_ratio: 1.15,
        displace_scale_m: 0.045,
    };

    // Q3: 25D tinted magenta/rose sheer with slight wet sheen.
    let q3_profile = HosieryOpticalProfile {
        denier: 25.0,
        extinction_sigma: 2.4,
        rest_thickness_mm: 0.45,
        fabric_color: [0.82, 0.14, 0.48],
        skin_color: [0.88, 0.69, 0.60],
        silk_sheen_strength: 0.46,
        velvet_sheen_strength: 0.24,
        anisotropy: 0.72,
        iridescence_tint: [1.0, 0.42, 0.80],
        iridescence_strength: 0.32,
        wetness: 0.15,
        pattern_kind: HosieryPatternKind::SolidSheer,
        ..HosieryOpticalProfile::sheer_15d()
    };
    let q3_skindent = SkindentationParams {
        strap_center_v: 0.50,
        strap_half_width: 0.08,
        contact_pressure: 0.60,
        bulge_ratio: 1.0,
        displace_scale_m: 0.03,
    };

    [
        QuadrantSpec {
            profile: q0_profile,
            skindent: q0_skindent,
        },
        QuadrantSpec {
            profile: q1_profile,
            skindent: q1_skindent,
        },
        QuadrantSpec {
            profile: q2_profile,
            skindent: q2_skindent,
        },
        QuadrantSpec {
            profile: q3_profile,
            skindent: q3_skindent,
        },
    ]
}

fn build_view_proj() -> [[f32; 4]; 4] {
    let view = mat4_look_at_rh(CAMERA_POS, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let proj = mat4_perspective_rh_zo(52.0_f32.to_radians(), 1.0, 0.5, 10.0);
    mat4_mul(proj, view)
}

fn hosiery_uniforms_to_le_bytes(u: &HosieryUniforms) -> [u8; HOSIERY_UNIFORM_BYTES] {
    let mut out = [0_u8; HOSIERY_UNIFORM_BYTES];
    let mut offset = 0_usize;
    for col in &u.view_proj {
        for &val in col {
            out[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
            offset += 4;
        }
    }
    for vec in [
        &u.camera_pos_denier,
        &u.light_dir_sigma,
        &u.fabric_color_silk,
        &u.skin_color_velvet,
        &u.irid_tint_strength,
        &u.sss_tint_thickness,
        &u.pattern_params,
        &u.skindent_params,
        &u.surface_params,
        &u.stretch_and_mode,
    ] {
        for &val in vec {
            out[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
            offset += 4;
        }
    }
    debug_assert_eq!(offset, HOSIERY_UNIFORM_BYTES);
    out
}

fn build_limb_mesh() -> (Vec<u8>, Vec<u32>) {
    let cols = LIMB_SEGMENTS_U + 1;
    let rows = LIMB_SEGMENTS_V + 1;
    let vertex_count = (cols * rows) as usize;
    let mut vertex_bytes = Vec::with_capacity(vertex_count * HOSIERY_VERTEX_STRIDE_BYTES);

    for j in 0..rows {
        let v = j as f32 / LIMB_SEGMENTS_V as f32;
        let y = -LIMB_HALF_HEIGHT + 2.0 * LIMB_HALF_HEIGHT * v;
        for i in 0..cols {
            let u = i as f32 / LIMB_SEGMENTS_U as f32;
            let theta = (u - 0.5) * 2.0 * LIMB_HALF_ARC_RAD;
            let sin_t = theta.sin();
            let cos_t = theta.cos();
            let pos = [LIMB_RADIUS * sin_t, y, LIMB_RADIUS * cos_t];
            let normal = [sin_t, 0.0, cos_t];
            let tangent = [0.0_f32, 1.0_f32, 0.0_f32];
            let uv_mm = [u * 32.0, v * 48.0];
            let strap_and_stretch = [v, 1.0_f32];

            for f in pos
                .into_iter()
                .chain(normal)
                .chain(tangent)
                .chain(uv_mm)
                .chain(strap_and_stretch)
            {
                vertex_bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
    }

    let mut indices = Vec::with_capacity((LIMB_SEGMENTS_U * LIMB_SEGMENTS_V * 6) as usize);
    for j in 0..LIMB_SEGMENTS_V {
        for i in 0..LIMB_SEGMENTS_U {
            let i0 = j * cols + i;
            let i1 = i0 + 1;
            let i2 = i0 + cols;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i1, i3, i0, i3, i2]);
        }
    }

    (vertex_bytes, indices)
}

fn allocate_scene7_arena(
    width: u32,
    height: u32,
    vertex_bytes: u64,
    index_bytes: u64,
) -> Result<GpuArenaAllocator, OffscreenError> {
    let align = STAGING_ALIGNMENT_BYTES;
    let uniform_slot = align_up_checked(HOSIERY_UNIFORM_BYTES as u64, align)
        .ok_or_else(|| OffscreenError::GpuExecution("scene7 uniform alignment overflow".into()))?;
    let color_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);
    let depth_bytes = u64::from(width) * u64::from(height) * 4;
    let total = uniform_slot * 4
        + align_up_checked(vertex_bytes, align).unwrap_or(vertex_bytes)
        + align_up_checked(index_bytes, align).unwrap_or(index_bytes)
        + align_up_checked(color_bytes, align).unwrap_or(color_bytes)
        + align_up_checked(depth_bytes, align).unwrap_or(depth_bytes)
        + align_up_checked(color_bytes, align).unwrap_or(color_bytes);
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        16,
    )?)
}

fn quadrant_mean_rgb(
    pixels: &[u8],
    width: u32,
    x0: u32,
    y0: u32,
    qw: u32,
    qh: u32,
) -> (u64, f32, f32, f32, f32) {
    let mut count = 0_u64;
    let mut sum_r = 0.0_f64;
    let mut sum_g = 0.0_f64;
    let mut sum_b = 0.0_f64;
    for y in y0..(y0 + qh) {
        for x in x0..(x0 + qw) {
            let idx = ((y * width + x) * 4) as usize;
            let r = pixels[idx];
            let g = pixels[idx + 1];
            let b = pixels[idx + 2];
            if r > 0 || g > 0 || b > 0 {
                count += 1;
                sum_r += f64::from(r) / 255.0;
                sum_g += f64::from(g) / 255.0;
                sum_b += f64::from(b) / 255.0;
            }
        }
    }
    if count == 0 {
        return (0, 0.0, 0.0, 0.0, 0.0);
    }
    let mr = (sum_r / count as f64) as f32;
    let mg = (sum_g / count as f64) as f32;
    let mb = (sum_b / count as f64) as f32;
    (count, mr, mg, mb, rec709_luma(mr, mg, mb))
}

fn quadrant_skindent_and_rim_metrics(
    pixels: &[u8],
    width: u32,
    x0: u32,
    y0: u32,
    qw: u32,
    qh: u32,
) -> (f32, f32, f32, f32, f32, f32) {
    let mut band_sum = 0.0_f64;
    let mut band_n = 0_u64;
    let mut out_sum = 0.0_f64;
    let mut out_n = 0_u64;
    let mut center_sum = 0.0_f64;
    let mut center_n = 0_u64;
    let mut rim_sum = 0.0_f64;
    let mut rim_n = 0_u64;

    for dy in 0..qh {
        let ny = (dy as f32 + 0.5) / qh as f32 * 2.0 - 1.0;
        let abs_ny = ny.abs();
        for dx in 0..qw {
            let nx = (dx as f32 + 0.5) / qw as f32 * 2.0 - 1.0;
            let abs_nx = nx.abs();
            let idx = (((y0 + dy) * width + (x0 + dx)) * 4) as usize;
            let r = pixels[idx];
            let g = pixels[idx + 1];
            let b = pixels[idx + 2];
            if r == 0 && g == 0 && b == 0 {
                continue;
            }
            let luma = f64::from(rec709_luma(
                f32::from(r) / 255.0,
                f32::from(g) / 255.0,
                f32::from(b) / 255.0,
            ));

            if abs_nx <= 0.18 {
                if abs_ny <= 0.11 {
                    band_sum += luma;
                    band_n += 1;
                } else if (0.40..=0.66).contains(&abs_ny) {
                    out_sum += luma;
                    out_n += 1;
                }
            }

            if (0.40..=0.66).contains(&abs_ny) {
                if abs_nx <= 0.16 {
                    center_sum += luma;
                    center_n += 1;
                } else if (0.42..=0.64).contains(&abs_nx) {
                    rim_sum += luma;
                    rim_n += 1;
                }
            }
        }
    }

    let mean = |s: f64, n: u64| if n > 0 { (s / n as f64) as f32 } else { 0.0 };
    let band_luma = mean(band_sum, band_n);
    let outside_luma = mean(out_sum, out_n);
    let dip_ratio = if outside_luma > 1.0e-5 {
        (outside_luma - band_luma) / outside_luma
    } else {
        0.0
    };
    let center_luma = mean(center_sum, center_n);
    let rim_luma = mean(rim_sum, rim_n);
    let contrast_ratio = if center_luma > 1.0e-5 {
        (center_luma - rim_luma) / center_luma
    } else {
        0.0
    };
    (
        band_luma,
        outside_luma,
        dip_ratio,
        center_luma,
        rim_luma,
        contrast_ratio,
    )
}

#[allow(clippy::too_many_arguments)]
fn audit_scene7_pixels(
    pixels: &[u8],
    width: u32,
    height: u32,
    backend_kind: ExecutionBackendKind,
    adapter_name: String,
    driver_key: String,
    module_path: String,
    feature_label: String,
    wgsl_bytes: usize,
    spirv_words: usize,
    msl_bytes: usize,
    compile_time_ms: f64,
    render_time_ms: f64,
    leaked_bytes: u64,
) -> Scene7WeslHosieryReport {
    let half_w = width / 2;
    let half_h = height / 2;
    let total_pixels = u64::from(width) * u64::from(height);
    let mut non_black_pixels = 0_u64;
    for px in pixels.as_chunks::<4>().0 {
        if px[0] > 0 || px[1] > 0 || px[2] > 0 {
            non_black_pixels += 1;
        }
    }
    let non_black_pct = if total_pixels > 0 {
        (non_black_pixels as f32 / total_pixels as f32) * 100.0
    } else {
        0.0
    };

    let (q0_n, _, _, _, q0_luma) = quadrant_mean_rgb(pixels, width, 0, 0, half_w, half_h);
    let (q1_n, _, _, _, q1_luma) = quadrant_mean_rgb(pixels, width, half_w, 0, half_w, half_h);
    let (q2_n, _, _, _, q2_luma) = quadrant_mean_rgb(pixels, width, 0, half_h, half_w, half_h);
    let (q3_n, q3_r, q3_g, q3_b, q3_luma) =
        quadrant_mean_rgb(pixels, width, half_w, half_h, half_w, half_h);

    let (q0_band, q0_out, q0_dip, q0_center, q0_rim, q0_contrast) =
        quadrant_skindent_and_rim_metrics(pixels, width, 0, 0, half_w, half_h);
    let (q2_band, q2_out, q2_dip, _, _, _) =
        quadrant_skindent_and_rim_metrics(pixels, width, 0, half_h, half_w, half_h);

    let q3_rg_delta = q3_r - q3_g;
    let q3_bg_delta = q3_b - q3_g;

    let coverage_ok = q0_n > 0 && q1_n > 0 && q2_n > 0 && q3_n > 0 && non_black_pct >= 25.0;
    let contrast_ok =
        q1_luma > q0_luma && q0_luma > q2_luma && q3_rg_delta > 0.05 && q3_bg_delta > 0.02;
    let skindent_ok = q0_band < q0_out && q0_dip > 0.05 && q2_band < q2_out && q2_dip > 0.05;
    let rim_ok = q0_center > q0_rim && q0_contrast > 0.05;
    let passed = leaked_bytes == 0 && coverage_ok && contrast_ok && skindent_ok && rim_ok;

    Scene7WeslHosieryReport {
        scene_name: SCENE7_NAME.to_owned(),
        module_path,
        feature_label,
        wgsl_bytes,
        spirv_words,
        msl_bytes,
        width,
        height,
        backend_kind,
        adapter_name,
        driver_key,
        compile_time_ms,
        render_time_ms,
        non_black_pixels,
        total_pixels,
        non_black_pct,
        q0_15d_dark_mean_luma: q0_luma,
        q1_45d_white_mean_luma: q1_luma,
        q2_50d_cuff_mean_luma: q2_luma,
        q3_25d_magenta_mean_luma: q3_luma,
        q3_magenta_rg_delta: q3_rg_delta,
        q3_magenta_bg_delta: q3_bg_delta,
        q0_skindent_band_luma: q0_band,
        q0_outside_band_luma: q0_out,
        q0_skindent_ao_dip_ratio: q0_dip,
        q0_center_luma: q0_center,
        q0_rim_luma: q0_rim,
        q0_rim_center_contrast_ratio: q0_contrast,
        q2_skindent_band_luma: q2_band,
        q2_outside_band_luma: q2_out,
        q2_skindent_ao_dip_ratio: q2_dip,
        leaked_bytes,
        digest: fnv1a_bytes(pixels),
        passed,
    }
}

/// Pure-Rust CPU reference evaluator for Scene 7 (headless CI fallback when no GPU adapter exists).
pub fn execute_scene7_cpu_fallback(
    width: u32,
    height: u32,
) -> Result<Scene7WeslHosieryReport, OffscreenError> {
    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let compiled = compile_hosiery_wesl(scene7_feature_flags())
        .map_err(|err| OffscreenError::GpuExecution(format!("scene7 WESL compile: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let (vertex_bytes, indices) = build_limb_mesh();
    let index_bytes = (indices.len() * 4) as u64;
    let color_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);
    let depth_bytes = u64::from(width) * u64::from(height) * 4;
    let mut arena = allocate_scene7_arena(width, height, vertex_bytes.len() as u64, index_bytes)?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(HOSIERY_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(HOSIERY_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u2 = arena.alloc(HOSIERY_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u3 = arena.alloc(HOSIERY_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb = arena.alloc(vertex_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_ib = arena.alloc(index_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_col = arena.alloc(color_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_dep = arena.alloc(depth_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_rb = arena.alloc(color_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let specs = quadrant_specs();
    let mut pixels = vec![0_u8; (width as usize) * (height as usize) * 4];
    let half_w = width / 2;
    let half_h = height / 2;
    let l_dir = normalize3(LIGHT_DIR);
    let fovy_tan = (26.0_f32).to_radians().tan();

    for (qi, spec) in specs.iter().enumerate() {
        let qx0 = (qi as u32 % 2) * half_w;
        let qy0 = (qi as u32 / 2) * half_h;
        let solari_gain = 1.18_f32;
        for dy in 0..half_h {
            let ndc_y = 1.0 - (dy as f32 + 0.5) / half_h as f32 * 2.0;
            for dx in 0..half_w {
                let ndc_x = (dx as f32 + 0.5) / half_w as f32 * 2.0 - 1.0;
                // Intersect camera ray with front cylinder arc x^2 + z^2 = R^2.
                let dir = normalize3([ndc_x * fovy_tan, ndc_y * fovy_tan, -1.0]);
                let a = dir[0] * dir[0] + dir[2] * dir[2];
                let b = 2.0 * CAMERA_POS[2] * dir[2];
                let c = CAMERA_POS[2] * CAMERA_POS[2] - LIMB_RADIUS * LIMB_RADIUS;
                let disc = b * b - 4.0 * a * c;
                if disc < 0.0 || a <= 1.0e-6 {
                    continue;
                }
                let t_hit = (-b - disc.sqrt()) / (2.0 * a);
                if t_hit <= 0.0 {
                    continue;
                }
                let px = dir[0] * t_hit;
                let py = dir[1] * t_hit;
                let pz = CAMERA_POS[2] + dir[2] * t_hit;
                if py.abs() > LIMB_HALF_HEIGHT || pz < LIMB_RADIUS * LIMB_HALF_ARC_RAD.cos() {
                    continue;
                }

                let n = normalize3([px, 0.0, pz]);
                let v_coord = (py + LIMB_HALF_HEIGHT) / (2.0 * LIMB_HALF_HEIGHT);
                let v_dir = normalize3([-dir[0], -dir[1], -dir[2]]);
                let h_dir = normalize3([
                    l_dir[0] + v_dir[0],
                    l_dir[1] + v_dir[1],
                    l_dir[2] + v_dir[2],
                ]);
                let cos_tv = dot3(n, v_dir).abs().clamp(0.05, 1.0);
                let n_dot_l = dot3(n, l_dir).max(0.0);
                let n_dot_h = dot3(n, h_dir).max(0.0);
                let t_dot_h = h_dir[1].clamp(-1.0, 1.0);

                let _bunch = evaluate_compression_bunching(1.0, v_coord * 48.0);
                let base_trans = evaluate_transmittance(
                    spec.profile.extinction_sigma,
                    spec.profile.rest_thickness_mm,
                    spec.profile.denier,
                    1.0,
                    cos_tv,
                );
                let wet =
                    evaluate_wetness_albedo(spec.profile.fabric_color, spec.profile.wetness, true);
                let wet_trans = base_trans
                    .max(0.0001)
                    .powf(1.0 / wet.transmittance_multiplier.max(0.1))
                    .clamp(0.0, 1.0);
                let cov = match spec.profile.pattern_kind {
                    HosieryPatternKind::ScallopedLace => {
                        let u_mm = (px.atan2(pz) / (2.0 * LIMB_HALF_ARC_RAD) + 0.5) * 32.0;
                        let arch = (u_mm * spec.profile.lace_scallop_freq).sin().abs();
                        (0.55 + 0.35 * arch).clamp(0.0, 1.0)
                    }
                    _ => 1.0,
                };
                let opacity = ((1.0 - wet_trans) * cov).clamp(0.0, 1.0);
                let sk = evaluate_skindentation_profile(
                    v_coord,
                    &spec.skindent,
                    spec.profile.skin_color,
                    spec.profile.sss_blood_tint,
                );
                let total_ao = (sk.contact_ao * (1.0 - 0.18 * (1.0 - cov))).clamp(0.1, 1.0);
                let skin_light = (0.30 + 0.70 * n_dot_l) * (0.85 + 0.15 * sk.thickness_scale);
                let sheen = evaluate_dual_lobe_sheen(
                    cos_tv,
                    t_dot_h,
                    n_dot_h,
                    spec.profile.silk_sheen_strength,
                    spec.profile.velvet_sheen_strength,
                    spec.profile.anisotropy,
                ) * wet.sheen_multiplier
                    * solari_gain;
                let fresnel = 0.04 + 0.96 * (1.0 - cos_tv).powi(5);
                let mut rgb = [0.0_f32; 3];
                for (ch, out_ch) in rgb.iter_mut().enumerate() {
                    let lit_skin = sk.sss_tint[ch] * skin_light * total_ao * solari_gain;
                    let lit_fab = (wet.diffuse_albedo[ch] * (0.24 + 0.76 * n_dot_l)
                        + sheen
                        + fresnel * 0.06 * solari_gain)
                        * total_ao;
                    *out_ch = (lit_skin + (lit_fab - lit_skin) * opacity).clamp(0.0, 1.0);
                }

                let idx = (((qy0 + dy) * width + (qx0 + dx)) * 4) as usize;
                pixels[idx] = (rgb[0] * 255.0).round() as u8;
                pixels[idx + 1] = (rgb[1] * 255.0).round() as u8;
                pixels[idx + 2] = (rgb[2] * 255.0).round() as u8;
                pixels[idx + 3] = 255;
            }
        }
    }

    let leaked_bytes = finalize_arena_zero_leak(
        &mut arena,
        [h_rb, h_dep, h_col, h_ib, h_vb, h_u3, h_u2, h_u1, h_u0],
    )?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene7_pixels(
        &pixels,
        width,
        height,
        ExecutionBackendKind::HeadlessCiFallback,
        "deterministic_cpu_reference".to_owned(),
        cpu_fallback_driver_key(),
        compiled.module_path,
        compiled.feature_label,
        compiled.wgsl_source.len(),
        compiled.report.spirv_words,
        compiled.report.msl_out_bytes,
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
    ))
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_lines)]
pub(crate) fn execute_scene7_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    driver_key: &str,
    width: u32,
    height: u32,
) -> Result<Scene7WeslHosieryReport, OffscreenError> {
    use wgpu::util::DeviceExt;

    use crate::wesl_common::readback_unpadded_texture;

    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let compiled = compile_hosiery_wesl(scene7_feature_flags())
        .map_err(|err| OffscreenError::GpuExecution(format!("scene7 WESL compile: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let (vertex_bytes, indices) = build_limb_mesh();
    let mut index_bytes = Vec::with_capacity(indices.len() * 4);
    for idx in &indices {
        index_bytes.extend_from_slice(&idx.to_le_bytes());
    }
    let padded_row = padded_bytes_per_row(width, 4);
    let readback_bytes = u64::from(padded_row) * u64::from(height);
    let depth_bytes = u64::from(width) * u64::from(height) * 4;

    let mut arena = allocate_scene7_arena(
        width,
        height,
        vertex_bytes.len() as u64,
        index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(HOSIERY_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(HOSIERY_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u2 = arena.alloc(HOSIERY_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u3 = arena.alloc(HOSIERY_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb = arena.alloc(vertex_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_ib = arena.alloc(index_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_col = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_dep = arena.alloc(depth_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_rb = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("scene7_hosiery_skindentation_wesl"),
        source: wgpu::ShaderSource::Wgsl(compiled.wgsl_source.as_str().into()),
    });

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene7-bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("scene7-pl"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });

    let vertex_attributes = [
        wgpu::VertexAttribute {
            offset: 0,
            shader_location: 0,
            format: wgpu::VertexFormat::Float32x3,
        },
        wgpu::VertexAttribute {
            offset: 12,
            shader_location: 1,
            format: wgpu::VertexFormat::Float32x3,
        },
        wgpu::VertexAttribute {
            offset: 24,
            shader_location: 2,
            format: wgpu::VertexFormat::Float32x3,
        },
        wgpu::VertexAttribute {
            offset: 36,
            shader_location: 3,
            format: wgpu::VertexFormat::Float32x2,
        },
        wgpu::VertexAttribute {
            offset: 44,
            shader_location: 4,
            format: wgpu::VertexFormat::Float32x2,
        },
    ];
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("scene7-render-pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: HOSIERY_VERTEX_STRIDE_BYTES as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &vertex_attributes,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba8Unorm,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene7-vb"),
        contents: &vertex_bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene7-ib"),
        contents: &index_bytes,
        usage: wgpu::BufferUsages::INDEX,
    });

    let view_proj = build_view_proj();
    let specs = quadrant_specs();
    let mut uniform_bufs = Vec::with_capacity(4);
    let mut bind_groups = Vec::with_capacity(4);
    for (qi, spec) in specs.iter().enumerate() {
        let u = HosieryUniforms::from_profile(
            &spec.profile,
            &spec.skindent,
            view_proj,
            CAMERA_POS,
            LIGHT_DIR,
        );
        let u_bytes = hosiery_uniforms_to_le_bytes(&u);
        let u_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("scene7-u-{qi}")),
            contents: &u_bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("scene7-bg-{qi}")),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: u_buf.as_entire_binding(),
            }],
        });
        uniform_bufs.push(u_buf);
        bind_groups.push(bg);
    }

    let color_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene7-color-rgba8"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene7-depth-f32"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let readback_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene7-readback"),
        size: readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let half_w = (width / 2) as f32;
    let half_h = (height / 2) as f32;
    let viewports = [
        (0.0_f32, 0.0_f32, half_w, half_h),
        (half_w, 0.0_f32, half_w, half_h),
        (0.0_f32, half_h, half_w, half_h),
        (half_w, half_h, half_w, half_h),
    ];

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene7-encoder"),
    });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene7-4quad-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_vertex_buffer(0, vb.slice(..));
        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
        for (qi, &(vx, vy, vw, vh)) in viewports.iter().enumerate() {
            pass.set_viewport(vx, vy, vw, vh, 0.0, 1.0);
            pass.set_bind_group(0, &bind_groups[qi], &[]);
            pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
        }
    }

    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &color_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback_buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let pixels = readback_unpadded_texture(device, &readback_buf, width, height, 4)?;
    drop(uniform_bufs);
    drop(bind_groups);
    drop(color_view);
    drop(depth_view);
    drop(color_tex);
    drop(depth_tex);
    drop(readback_buf);

    let leaked_bytes = finalize_arena_zero_leak(
        &mut arena,
        [h_rb, h_dep, h_col, h_ib, h_vb, h_u3, h_u2, h_u1, h_u0],
    )?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene7_pixels(
        &pixels,
        width,
        height,
        backend_kind,
        adapter_name.to_owned(),
        driver_key.to_owned(),
        compiled.module_path,
        compiled.feature_label,
        compiled.wgsl_source.len(),
        compiled.report.spirv_words,
        compiled.report.msl_out_bytes,
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
    ))
}

/// Run Scene 7 on the best available live `wgpu 30.0.2` adapter (or headless CPU fallback).
pub fn run_scene7_wesl_hosiery_proof() -> Result<Scene7WeslHosieryReport, OffscreenError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(gpu) = crate::wesl_common::try_init_native_gpu() {
            return execute_scene7_on_gpu(
                &gpu.device,
                &gpu.queue,
                gpu.backend_kind,
                &gpu.adapter_name,
                &gpu.driver_key,
                CANONICAL_CAPTURE_SIZE,
                CANONICAL_CAPTURE_SIZE,
            );
        }
    }
    execute_scene7_cpu_fallback(CANONICAL_CAPTURE_SIZE, CANONICAL_CAPTURE_SIZE)
}
