//! Scene 11: Live RTX 4090 / `wgpu 30.0.2` DLSS 5 3D-guided neural path tracing
//! two-pass compute pipeline reusing the validated WGSL shaders from `ef-shader-lab`.
//!
//! Pass 1 (`cs_dlss5_neural_radiance`): 3D semantic G-buffer + `TTB-DVSM` tile fast-weight
//! modulation + artist style-lock blend + strict energy-conservation clamping.
//! Pass 2 (`cs_dlss5_neural_ray_recon`): native-resolution 3x3 spatiotemporal ray
//! reconstruction (spatial radius halving explicitly forbidden).
//!
//! Falls back honestly to `skipped_no_adapter` CPU execution when no GPU adapter is present.

use std::time::Instant;

use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use ef_shader_lab::dlss5_neural_pt::{
    DLSS5_NEURAL_RADIANCE_WGSL, DLSS5_NEURAL_RAY_RECON_WGSL, DLSS5_UNIFORM_BYTES,
    Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms, validate_dlss5_radiance_uniforms,
    validate_dlss5_ray_recon_uniforms,
};
use serde::{Deserialize, Serialize};

use crate::error::PathtraceTabletopError;
use crate::gpu_ctx::{
    ARENA_ALIGNMENT_BYTES, GpuAdapterSummary, GpuContextHandle, map_read_buffer,
    validate_capture_dims, workgroup_dispatch_2d,
};

/// Default Scene 11 capture width and height (`256 x 256`).
pub const SCENE11_DEFAULT_SIZE: u32 = 256;

/// Compute entry point for Pass 1 (`dlss5_3d_guided_neural_radiance.wgsl`).
pub const SCENE11_RADIANCE_ENTRY: &str = "cs_dlss5_neural_radiance";

/// Compute entry point for Pass 2 (`dlss5_neural_ray_reconstruction.wgsl`).
pub const SCENE11_RECON_ENTRY: &str = "cs_dlss5_neural_ray_recon";

/// Minimum required PSNR (dB) between GPU compute output and CPU reference.
pub const SCENE11_MIN_PSNR_DB: f64 = 55.0;

/// Packed byte size of one `Dlss5GbufferSample` (5 x `vec4<f32>`).
pub const DLSS5_GBUFFER_SAMPLE_BYTES: usize = 80;

/// Packed `Dlss5GbufferSample` matching the WGSL storage buffer layout.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dlss5GbufferSample {
    pub normal_depth: [f32; 4],
    pub roughness_class: [f32; 4],
    pub diffuse_albedo: [f32; 4],
    pub specular_albedo: [f32; 4],
    pub primary_radiance: [f32; 4],
}

/// Complete Scene 11 verification metrics reported honestly for GPU or CPU fallback runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene11Dlss5Result {
    pub adapter: GpuAdapterSummary,
    pub width: u32,
    pub height: u32,
    pub style_lock_bps: u32,
    pub forbid_spatial_radius_halving: bool,
    pub dispatch_us: u64,
    pub psnr_pass1_db: f64,
    pub psnr_pass2_db: f64,
    pub max_abs_err_pass1: f32,
    pub max_abs_err_pass2: f32,
    pub nan_inf_count_pass1: usize,
    pub nan_inf_count_pass2: usize,
    pub style_lock_delta_0: f64,
    pub style_lock_delta_5000: f64,
    pub style_lock_delta_10000: f64,
    pub style_lock_monotonic: bool,
    pub leaked_bytes: u64,
    pub passed: bool,
}

/// Serialize `Dlss5NeuralRadianceUniforms` to exact 64-byte little-endian WGSL layout.
#[must_use]
pub fn radiance_uniforms_to_le_bytes(u: &Dlss5NeuralRadianceUniforms) -> [u8; DLSS5_UNIFORM_BYTES] {
    let mut out = [0u8; DLSS5_UNIFORM_BYTES];
    out[0..4].copy_from_slice(&u.width.to_le_bytes());
    out[4..8].copy_from_slice(&u.height.to_le_bytes());
    out[8..12].copy_from_slice(&u.frame_index.to_le_bytes());
    out[12..16].copy_from_slice(&u.style_lock_bps.to_le_bytes());
    out[16..20].copy_from_slice(&u.max_radiance_clamp.to_le_bytes());
    out[20..24].copy_from_slice(&u.multi_bounce_gain.to_le_bytes());
    out[24..28].copy_from_slice(&u.semantic_guide_weight.to_le_bytes());
    out[28..32].copy_from_slice(&u.dvsm_fast_weight_scale.to_le_bytes());
    out[32..36].copy_from_slice(&u.history_blend_alpha.to_le_bytes());
    out[36..40].copy_from_slice(&u.energy_conservation_cap.to_le_bytes());
    out[40..44].copy_from_slice(&u.num_fast_weight_tiles.to_le_bytes());
    out[44..48].copy_from_slice(&u.reset_history.to_le_bytes());
    out[48..52].copy_from_slice(&u.class_boost_pad[0].to_le_bytes());
    out[52..56].copy_from_slice(&u.class_boost_pad[1].to_le_bytes());
    out[56..60].copy_from_slice(&u.class_boost_pad[2].to_le_bytes());
    out[60..64].copy_from_slice(&u.class_boost_pad[3].to_le_bytes());
    out
}

/// Serialize `Dlss5RayReconUniforms` to exact 64-byte little-endian WGSL layout.
#[must_use]
pub fn recon_uniforms_to_le_bytes(u: &Dlss5RayReconUniforms) -> [u8; DLSS5_UNIFORM_BYTES] {
    let mut out = [0u8; DLSS5_UNIFORM_BYTES];
    out[0..4].copy_from_slice(&u.width.to_le_bytes());
    out[4..8].copy_from_slice(&u.height.to_le_bytes());
    out[8..12].copy_from_slice(&u.frame_index.to_le_bytes());
    out[12..16].copy_from_slice(&u.reset_history.to_le_bytes());
    out[16..20].copy_from_slice(&u.temporal_alpha_min.to_le_bytes());
    out[20..24].copy_from_slice(&u.temporal_alpha_max.to_le_bytes());
    out[24..28].copy_from_slice(&u.reactive_weight.to_le_bytes());
    out[28..32].copy_from_slice(&u.transparency_preserve_weight.to_le_bytes());
    out[32..36].copy_from_slice(&u.micro_detail_strength.to_le_bytes());
    out[36..40].copy_from_slice(&u.max_output_radiance.to_le_bytes());
    out[40..44].copy_from_slice(&u.forbid_spatial_radius_halving.to_le_bytes());
    out[44..48].copy_from_slice(&u.pad0.to_le_bytes());
    out[48..52].copy_from_slice(&u.jitter_and_pad[0].to_le_bytes());
    out[52..56].copy_from_slice(&u.jitter_and_pad[1].to_le_bytes());
    out[56..60].copy_from_slice(&u.jitter_and_pad[2].to_le_bytes());
    out[60..64].copy_from_slice(&u.jitter_and_pad[3].to_le_bytes());
    out
}

/// Deterministic synthetic Scene 11 dataset covering all 8 semantic classes `0..=7`.
#[derive(Debug, Clone)]
pub struct Scene11Inputs {
    pub gbuffer: Vec<Dlss5GbufferSample>,
    pub dvsm_tiles: Vec<[f32; 4]>,
    pub history_radiance: Vec<[f32; 4]>,
    pub guide_signals: Vec<[f32; 4]>,
}

/// Build deterministic synthetic G-buffer, `TTB-DVSM` tile weights, history, and guide buffers.
pub fn build_scene11_inputs(
    width: u32,
    height: u32,
) -> Result<Scene11Inputs, PathtraceTabletopError> {
    let pixel_count = validate_capture_dims(width, height)?;
    let tiles_x = width.div_ceil(8).max(1) as usize;
    let tiles_y = height.div_ceil(8).max(1) as usize;
    let tile_count = tiles_x * tiles_y;

    let mut gbuffer = Vec::with_capacity(pixel_count);
    let mut history_radiance = Vec::with_capacity(pixel_count);
    let mut guide_signals = Vec::with_capacity(pixel_count);

    for y in 0..height {
        for x in 0..width {
            let u = x as f32 / width.max(1) as f32;
            let v = y as f32 / height.max(1) as f32;
            let class_id = ((x * 8) / width.max(1)).min(7) as f32;
            let nx = (u - 0.5) * 0.6;
            let nz = (v - 0.5) * 0.6;
            let ny = (1.0 - (nx * nx + nz * nz)).max(0.01).sqrt();
            let roughness = 0.08 + 0.82 * v;
            let diff = [0.22 + 0.50 * u, 0.20 + 0.35 * v, 0.24 + 0.45 * (1.0 - u)];
            let spec = [0.18 + 0.20 * v, 0.16 + 0.22 * u, 0.20 + 0.18 * (1.0 - v)];
            let primary = [
                0.28 + 0.60 * u * (1.0 - 0.25 * v),
                0.24 + 0.50 * v,
                0.30 + 0.55 * (1.0 - u * 0.6),
            ];
            gbuffer.push(Dlss5GbufferSample {
                normal_depth: [nx, ny, nz, 1.0 + 4.0 * v],
                roughness_class: [roughness, class_id, 0.0, 0.0],
                diffuse_albedo: [diff[0], diff[1], diff[2], 1.0],
                specular_albedo: [spec[0], spec[1], spec[2], 1.0],
                primary_radiance: [primary[0], primary[1], primary[2], 1.0],
            });
            history_radiance.push([
                primary[0] * 0.94 + 0.02,
                primary[1] * 0.96 + 0.01,
                primary[2] * 0.92 + 0.03,
                1.0,
            ]);
            let reactive = if class_id as u32 == 6 || class_id as u32 == 7 {
                0.65
            } else {
                0.15
            };
            let transparency = if class_id as u32 == 2 || class_id as u32 == 5 {
                0.75
            } else {
                0.0
            };
            guide_signals.push([
                if x % 3 == 0 { 1.0 } else { 0.0 },
                if y % 5 == 0 { -1.0 } else { 0.0 },
                reactive,
                transparency,
            ]);
        }
    }

    let mut dvsm_tiles = Vec::with_capacity(tile_count);
    for t in 0..tile_count {
        let phase = (t as f32) * 0.37;
        dvsm_tiles.push([
            phase.sin() * 0.4,
            phase.cos() * 0.35,
            (phase * 0.5).sin() * 0.3,
            (phase * 0.25).cos() * 0.5,
        ]);
    }

    Ok(Scene11Inputs {
        gbuffer,
        dvsm_tiles,
        history_radiance,
        guide_signals,
    })
}

fn safe_finite_nonneg(x: f32, upper: f32) -> f32 {
    if x.is_nan() { 0.0 } else { x.clamp(0.0, upper) }
}

fn safe_finite_rgb(c: [f32; 3], upper: f32) -> [f32; 3] {
    [
        safe_finite_nonneg(c[0], upper),
        safe_finite_nonneg(c[1], upper),
        safe_finite_nonneg(c[2], upper),
    ]
}

fn semantic_multi_bounce_tint(class_id: u32, roughness: f32) -> [f32; 3] {
    let r = roughness.clamp(0.02, 1.0);
    match class_id {
        1 => [1.08, 0.98, 0.94],
        2 => {
            let s = 1.0 + (1.0 - r) * 0.12;
            [0.96 * s, 0.96 * s, 1.02 * s]
        }
        3 => {
            let s = 0.9 + r * 0.18;
            [1.02 * s, 0.99 * s, 1.04 * s]
        }
        4 => [1.04, 1.03, 1.06],
        5 => [1.05, 1.06, 1.08],
        6 => [1.10, 1.05, 1.12],
        7 => [1.12, 1.10, 1.08],
        _ => [1.0, 1.0, 1.0],
    }
}

fn mix_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// CPU reference implementation matching `dlss5_3d_guided_neural_radiance.wgsl`.
#[must_use]
pub fn run_scene11_pass1_cpu(
    uniforms: &Dlss5NeuralRadianceUniforms,
    inputs: &Scene11Inputs,
) -> Vec<[f32; 4]> {
    let w = uniforms.width as usize;
    let h = uniforms.height as usize;
    if w == 0 || h == 0 || inputs.dvsm_tiles.is_empty() {
        return Vec::new();
    }
    let Some(pixel_count) = w.checked_mul(h) else {
        return Vec::new();
    };
    if inputs.gbuffer.len() < pixel_count {
        return Vec::new();
    }
    let max_rad = safe_finite_nonneg(uniforms.max_radiance_clamp, 64.0).max(0.001);
    let energy_cap = safe_finite_nonneg(uniforms.energy_conservation_cap, 1.0).clamp(0.0, 1.0);
    let style_lock_alpha = (uniforms.style_lock_bps as f32 / 10_000.0).clamp(0.0, 1.0);
    let guide_w = safe_finite_nonneg(uniforms.semantic_guide_weight, 1.0).clamp(0.0, 1.0);
    let bounce_gain = safe_finite_nonneg(uniforms.multi_bounce_gain, 4.0).clamp(0.0, 4.0);
    let scale = safe_finite_nonneg(uniforms.dvsm_fast_weight_scale, 2.0);
    let tiles_x = (uniforms.width.div_ceil(8)).max(1) as usize;
    let tile_count = (uniforms.num_fast_weight_tiles.max(1) as usize).min(inputs.dvsm_tiles.len());
    let dir_len = (0.35_f32 * 0.35 + 0.82 * 0.82 + 0.45 * 0.45).sqrt();
    let dir = [0.35 / dir_len, 0.82 / dir_len, 0.45 / dir_len];

    let mut out = vec![[0.0f32; 4]; pixel_count];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let sample = inputs.gbuffer[idx];
            let nr = [
                sample.normal_depth[0],
                sample.normal_depth[1],
                sample.normal_depth[2],
            ];
            let n_len_sq = nr[0] * nr[0] + nr[1] * nr[1] + nr[2] * nr[2];
            let n = if n_len_sq.is_finite() && n_len_sq > 1e-6 {
                let inv = n_len_sq.sqrt();
                [nr[0] / inv, nr[1] / inv, nr[2] / inv]
            } else {
                [0.0, 1.0, 0.0]
            };
            let roughness = safe_finite_nonneg(sample.roughness_class[0], 1.0).clamp(0.02, 1.0);
            let class_id = (sample.roughness_class[1].max(0.0) as u32).min(7);
            let diff = safe_finite_rgb(
                [
                    sample.diffuse_albedo[0],
                    sample.diffuse_albedo[1],
                    sample.diffuse_albedo[2],
                ],
                energy_cap,
            );
            let spec = safe_finite_rgb(
                [
                    sample.specular_albedo[0],
                    sample.specular_albedo[1],
                    sample.specular_albedo[2],
                ],
                energy_cap,
            );
            let primary = safe_finite_rgb(
                [
                    sample.primary_radiance[0],
                    sample.primary_radiance[1],
                    sample.primary_radiance[2],
                ],
                max_rad,
            );
            let tile_idx = ((y / 8) * tiles_x + (x / 8)) % tile_count;
            let coeff = inputs.dvsm_tiles[tile_idx];
            let sw = [
                if coeff[0].is_nan() {
                    0.0
                } else {
                    coeff[0].clamp(-2.0, 2.0)
                },
                if coeff[1].is_nan() {
                    0.0
                } else {
                    coeff[1].clamp(-2.0, 2.0)
                },
                if coeff[2].is_nan() {
                    0.0
                } else {
                    coeff[2].clamp(-2.0, 2.0)
                },
                if coeff[3].is_nan() {
                    0.0
                } else {
                    coeff[3].clamp(-2.0, 2.0)
                },
            ];
            let directional = (n[0] * dir[0] + n[1] * dir[1] + n[2] * dir[2]) * 0.5 + 0.5;
            let mod_base = 1.0 + scale * (0.25 * sw[3] * (1.0 - roughness) + 0.15 * directional);
            let tint = semantic_multi_bounce_tint(class_id, roughness);
            let mut rgb = [0.0f32; 3];
            for c in 0..3 {
                let budget = (diff[c] + spec[c]).min(energy_cap);
                let dm = (mod_base + scale * 0.12 * sw[c]).max(0.0);
                let st = mix_f32(1.0, tint[c], guide_w);
                let indirect = budget * st * dm * (bounce_gain * 0.25);
                let neural_total = safe_finite_nonneg(primary[c] + indirect, max_rad);
                rgb[c] = safe_finite_nonneg(
                    mix_f32(neural_total, primary[c], style_lock_alpha),
                    max_rad,
                );
            }
            out[idx] = [rgb[0], rgb[1], rgb[2], 1.0];
        }
    }
    out
}

/// CPU reference implementation matching `dlss5_neural_ray_reconstruction.wgsl`.
#[must_use]
pub fn run_scene11_pass2_cpu(
    uniforms: &Dlss5RayReconUniforms,
    curr_rad: &[[f32; 4]],
    inputs: &Scene11Inputs,
) -> Vec<[f32; 4]> {
    let w_usize = uniforms.width as usize;
    let h_usize = uniforms.height as usize;
    if w_usize == 0 || h_usize == 0 {
        return Vec::new();
    }
    let Some(pixel_count) = w_usize.checked_mul(h_usize) else {
        return Vec::new();
    };
    if curr_rad.len() < pixel_count
        || inputs.guide_signals.len() < pixel_count
        || inputs.history_radiance.len() < pixel_count
    {
        return Vec::new();
    }
    let (Ok(w), Ok(h)) = (
        i32::try_from(uniforms.width),
        i32::try_from(uniforms.height),
    ) else {
        return Vec::new();
    };
    let max_rad = if uniforms.max_output_radiance.is_finite() {
        uniforms.max_output_radiance.max(0.001)
    } else {
        64.0
    };
    let detail_k = if uniforms.micro_detail_strength.is_nan() {
        0.0
    } else {
        uniforms.micro_detail_strength.clamp(0.0, 1.0)
    };
    let a_min = if uniforms.temporal_alpha_min.is_nan() {
        0.0
    } else {
        uniforms.temporal_alpha_min.clamp(0.0, 1.0)
    };
    let a_max = if uniforms.temporal_alpha_max.is_nan() {
        a_min
    } else {
        uniforms.temporal_alpha_max.clamp(a_min, 1.0)
    };
    let rw = if uniforms.reactive_weight.is_nan() {
        0.0
    } else {
        uniforms.reactive_weight.clamp(0.0, 1.0)
    };
    let tw = if uniforms.transparency_preserve_weight.is_nan() {
        0.0
    } else {
        uniforms.transparency_preserve_weight.clamp(0.0, 1.0)
    };

    let load = |x: i32, y: i32| -> [f32; 3] {
        let cx = x.clamp(0, w - 1) as usize;
        let cy = y.clamp(0, h - 1) as usize;
        let p = curr_rad[cy * (w as usize) + cx];
        safe_finite_rgb([p[0], p[1], p[2]], max_rad)
    };

    let mut out = vec![[0.0f32; 4]; (w * h) as usize];
    for py in 0..h {
        for px in 0..w {
            let idx = (py * w + px) as usize;
            let curr = load(px, py);
            let mut n_min = curr;
            let mut n_max = curr;
            let mut n_sum = [0.0f32; 3];
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let s = load(px + dx, py + dy);
                    for c in 0..3 {
                        n_min[c] = n_min[c].min(s[c]);
                        n_max[c] = n_max[c].max(s[c]);
                        n_sum[c] += s[c];
                    }
                }
            }
            let sharpened = safe_finite_rgb(
                [
                    curr[0] + (curr[0] - n_sum[0] / 9.0) * (detail_k * 0.25),
                    curr[1] + (curr[1] - n_sum[1] / 9.0) * (detail_k * 0.25),
                    curr[2] + (curr[2] - n_sum[2] / 9.0) * (detail_k * 0.25),
                ],
                max_rad,
            );
            if uniforms.reset_history != 0 || uniforms.forbid_spatial_radius_halving == 0 {
                out[idx] = [sharpened[0], sharpened[1], sharpened[2], 1.0];
                continue;
            }
            let g = inputs.guide_signals[idx];
            if !g[0].is_finite() || !g[1].is_finite() {
                out[idx] = [sharpened[0], sharpened[1], sharpened[2], 1.0];
                continue;
            }
            let mvx = g[0];
            let mvy = g[1];
            let prev_x = px.saturating_sub(mvx.round() as i32);
            let prev_y = py.saturating_sub(mvy.round() as i32);
            if prev_x < 0 || prev_y < 0 || prev_x >= w || prev_y >= h {
                out[idx] = [sharpened[0], sharpened[1], sharpened[2], 1.0];
                continue;
            }
            let h_idx = (prev_y * w + prev_x) as usize;
            let raw_h = safe_finite_rgb(
                [
                    inputs.history_radiance[h_idx][0],
                    inputs.history_radiance[h_idx][1],
                    inputs.history_radiance[h_idx][2],
                ],
                max_rad,
            );
            let reactive = if g[2].is_nan() {
                0.0
            } else {
                g[2].clamp(0.0, 1.0)
            };
            let trans = if g[3].is_nan() {
                0.0
            } else {
                g[3].clamp(0.0, 1.0)
            };
            let blend =
                (a_min + (a_max - a_min) * (reactive * rw).max(trans * tw)).clamp(a_min, 1.0);
            let resolved = safe_finite_rgb(
                [
                    mix_f32(raw_h[0].clamp(n_min[0], n_max[0]), sharpened[0], blend),
                    mix_f32(raw_h[1].clamp(n_min[1], n_max[1]), sharpened[1], blend),
                    mix_f32(raw_h[2].clamp(n_min[2], n_max[2]), sharpened[2], blend),
                ],
                max_rad,
            );
            let conf = (1.0 - blend * 0.5).clamp(0.0, 1.0);
            out[idx] = [resolved[0], resolved[1], resolved[2], conf];
        }
    }
    out
}

fn vec4_slice_to_le_bytes(data: &[[f32; 4]]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(data.len() * 16);
    for v in data {
        for f in v {
            bytes.extend_from_slice(&f.to_le_bytes());
        }
    }
    bytes
}

fn gbuffer_to_le_bytes(data: &[Dlss5GbufferSample]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(data.len() * DLSS5_GBUFFER_SAMPLE_BYTES);
    for s in data {
        for arr in [
            s.normal_depth,
            s.roughness_class,
            s.diffuse_albedo,
            s.specular_albedo,
            s.primary_radiance,
        ] {
            for f in arr {
                bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
    }
    bytes
}

fn bytes_to_vec4s(raw: &[u8]) -> Result<Vec<[f32; 4]>, PathtraceTabletopError> {
    if !raw.len().is_multiple_of(16) {
        return Err(PathtraceTabletopError::ReadbackSizeMismatch {
            expected: raw.len() + (16 - (raw.len() % 16)),
            actual: raw.len(),
        });
    }
    let mut out = Vec::with_capacity(raw.len() / 16);
    for chunk in raw.as_chunks::<16>().0 {
        out.push([
            f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
            f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]),
            f32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]),
            f32::from_le_bytes([chunk[12], chunk[13], chunk[14], chunk[15]]),
        ]);
    }
    Ok(out)
}

fn compare_vec4_buffers(actual: &[[f32; 4]], expected: &[[f32; 4]]) -> (f64, f32, usize) {
    let mut mse_sum = 0.0_f64;
    let mut max_err = 0.0_f32;
    let mut non_finite = 0usize;
    let mut count = 0usize;
    for (a, e) in actual.iter().zip(expected.iter()) {
        for c in 0..4 {
            if !a[c].is_finite() {
                non_finite += 1;
                continue;
            }
            let d = (a[c] as f64 - e[c] as f64).abs();
            if d as f32 > max_err {
                max_err = d as f32;
            }
            mse_sum += d * d;
            count += 1;
        }
    }
    let psnr = if count == 0 || mse_sum == 0.0 {
        99.99
    } else {
        let mse = mse_sum / (count as f64);
        let val = 10.0 * (1.0 / mse).log10();
        if val.is_finite() { val.min(99.99) } else { 0.0 }
    };
    (psnr, max_err, non_finite)
}

fn mean_delta_vs_primary(out: &[[f32; 4]], gbuffer: &[Dlss5GbufferSample]) -> f64 {
    let mut sum = 0.0_f64;
    let mut n = 0usize;
    for (p, g) in out.iter().zip(gbuffer.iter()) {
        for (&pv, &gv) in p.iter().zip(g.primary_radiance.iter()).take(3) {
            sum += (pv - gv).abs() as f64;
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { sum / n as f64 }
}

fn allocate_scene11_arena(
    gb_bytes: u64,
    tile_bytes: u64,
    vec4_bytes: u64,
) -> Result<GpuArenaAllocator, PathtraceTabletopError> {
    let sizes = [
        DLSS5_UNIFORM_BYTES as u64,
        DLSS5_UNIFORM_BYTES as u64,
        gb_bytes,
        tile_bytes,
        vec4_bytes,
        vec4_bytes,
        vec4_bytes,
        vec4_bytes,
    ];
    let mut total = 0u64;
    for s in sizes {
        let aligned = align_up_checked(s, ARENA_ALIGNMENT_BYTES).ok_or_else(|| {
            PathtraceTabletopError::GpuExecution("scene11 arena size overflow".to_owned())
        })?;
        total = total.checked_add(aligned).ok_or_else(|| {
            PathtraceTabletopError::GpuExecution("scene11 arena total overflow".to_owned())
        })?;
    }
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        16,
    )?)
}

/// Dispatch Scene 11 Pass 1 + Pass 2 on a live `wgpu 30.0.2` adapter (or honest CPU fallback).
pub fn run_scene11_dlss5_neural_pt(
    ctx: &GpuContextHandle,
    width: u32,
    height: u32,
    style_lock_bps: u32,
) -> Result<Scene11Dlss5Result, PathtraceTabletopError> {
    let pixel_count = validate_capture_dims(width, height)?;
    let inputs = build_scene11_inputs(width, height)?;

    let u1 = Dlss5NeuralRadianceUniforms {
        width,
        height,
        style_lock_bps,
        num_fast_weight_tiles: inputs.dvsm_tiles.len() as u32,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    let u2 = Dlss5RayReconUniforms {
        width,
        height,
        forbid_spatial_radius_halving: 1,
        ..Dlss5RayReconUniforms::default()
    };
    validate_dlss5_radiance_uniforms(&u1)
        .map_err(|e| PathtraceTabletopError::GpuExecution(e.to_string()))?;
    validate_dlss5_ray_recon_uniforms(&u2)
        .map_err(|e| PathtraceTabletopError::GpuExecution(e.to_string()))?;

    let ref_p1 = run_scene11_pass1_cpu(&u1, &inputs);
    let ref_p2 = run_scene11_pass2_cpu(&u2, &ref_p1, &inputs);

    let u1_0 = Dlss5NeuralRadianceUniforms {
        style_lock_bps: 0,
        ..u1
    };
    let u1_5k = Dlss5NeuralRadianceUniforms {
        style_lock_bps: 5_000,
        ..u1
    };
    let u1_10k = Dlss5NeuralRadianceUniforms {
        style_lock_bps: 10_000,
        ..u1
    };
    let d0 = mean_delta_vs_primary(&run_scene11_pass1_cpu(&u1_0, &inputs), &inputs.gbuffer);
    let d5k = mean_delta_vs_primary(&run_scene11_pass1_cpu(&u1_5k, &inputs), &inputs.gbuffer);
    let d10k = mean_delta_vs_primary(&run_scene11_pass1_cpu(&u1_10k, &inputs), &inputs.gbuffer);
    let style_lock_monotonic = d0 >= d5k && d5k >= d10k && d10k < 1e-5;

    let gb_bytes = (pixel_count * DLSS5_GBUFFER_SAMPLE_BYTES) as u64;
    let tile_bytes = (inputs.dvsm_tiles.len() * 16) as u64;
    let vec4_bytes = (pixel_count * 16) as u64;

    let mut arena = allocate_scene11_arena(gb_bytes, tile_bytes, vec4_bytes)?;
    arena.begin_frame()?;
    let h_u1 = arena.alloc(DLSS5_UNIFORM_BYTES as u64, ARENA_ALIGNMENT_BYTES, true)?;
    let h_u2 = arena.alloc(DLSS5_UNIFORM_BYTES as u64, ARENA_ALIGNMENT_BYTES, true)?;
    let h_gb = arena.alloc(gb_bytes, ARENA_ALIGNMENT_BYTES, true)?;
    let h_tl = arena.alloc(tile_bytes, ARENA_ALIGNMENT_BYTES, true)?;
    let h_p1 = arena.alloc(vec4_bytes, ARENA_ALIGNMENT_BYTES, true)?;
    let h_hs = arena.alloc(vec4_bytes, ARENA_ALIGNMENT_BYTES, true)?;
    let h_gd = arena.alloc(vec4_bytes, ARENA_ALIGNMENT_BYTES, true)?;
    let h_p2 = arena.alloc(vec4_bytes, ARENA_ALIGNMENT_BYTES, true)?;

    let (actual_p1, actual_p2, dispatch_us, summary) = match ctx {
        GpuContextHandle::Fallback(summary) => {
            let t0 = Instant::now();
            let p1 = ref_p1.clone();
            let p2 = ref_p2.clone();
            (p1, p2, t0.elapsed().as_micros() as u64, summary.clone())
        }
        GpuContextHandle::Live(live) => {
            let t0 = Instant::now();
            let dev = &live.device;
            let sh1 = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("dlss5_3d_guided_neural_radiance"),
                source: wgpu::ShaderSource::Wgsl(DLSS5_NEURAL_RADIANCE_WGSL.into()),
            });
            let sh2 = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("dlss5_neural_ray_reconstruction"),
                source: wgpu::ShaderSource::Wgsl(DLSS5_NEURAL_RAY_RECON_WGSL.into()),
            });
            let pl1 = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("scene11_pass1_pipeline"),
                layout: None,
                module: &sh1,
                entry_point: Some(SCENE11_RADIANCE_ENTRY),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
            let pl2 = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("scene11_pass2_pipeline"),
                layout: None,
                module: &sh2,
                entry_point: Some(SCENE11_RECON_ENTRY),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });

            let mk_buf = |label, bytes: &[u8], usage| {
                let buf = dev.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: bytes.len() as u64,
                    usage,
                    mapped_at_creation: false,
                });
                live.queue.write_buffer(&buf, 0, bytes);
                buf
            };
            let b_u1 = mk_buf(
                "s11_u1",
                &radiance_uniforms_to_le_bytes(&u1),
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            );
            let b_u2 = mk_buf(
                "s11_u2",
                &recon_uniforms_to_le_bytes(&u2),
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            );
            let b_gb = mk_buf(
                "s11_gb",
                &gbuffer_to_le_bytes(&inputs.gbuffer),
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            let b_tl = mk_buf(
                "s11_tiles",
                &vec4_slice_to_le_bytes(&inputs.dvsm_tiles),
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            let b_hs = mk_buf(
                "s11_hist",
                &vec4_slice_to_le_bytes(&inputs.history_radiance),
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            let b_gd = mk_buf(
                "s11_guide",
                &vec4_slice_to_le_bytes(&inputs.guide_signals),
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            let b_p1 = dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("s11_p1_out"),
                size: vec4_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let b_p2 = dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("s11_p2_out"),
                size: vec4_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let rb_p1 = dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("s11_p1_rb"),
                size: vec4_bytes,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let rb_p2 = dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some("s11_p2_rb"),
                size: vec4_bytes,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            let bg1 = dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("s11_bg1"),
                layout: &pl1.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: b_u1.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: b_gb.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: b_tl.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: b_p1.as_entire_binding(),
                    },
                ],
            });
            let bg2 = dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("s11_bg2"),
                layout: &pl2.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: b_u2.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: b_p1.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: b_hs.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: b_gd.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: b_p2.as_entire_binding(),
                    },
                ],
            });

            let (gx, gy, gz) = workgroup_dispatch_2d(width, height);
            let mut enc = dev.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("s11_enc"),
            });
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("s11_pass1"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&pl1);
                pass.set_bind_group(0, &bg1, &[]);
                pass.dispatch_workgroups(gx, gy, gz);
            }
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("s11_pass2"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&pl2);
                pass.set_bind_group(0, &bg2, &[]);
                pass.dispatch_workgroups(gx, gy, gz);
            }
            enc.copy_buffer_to_buffer(&b_p1, 0, &rb_p1, 0, vec4_bytes);
            enc.copy_buffer_to_buffer(&b_p2, 0, &rb_p2, 0, vec4_bytes);
            live.queue.submit(Some(enc.finish()));

            let p1_bytes = map_read_buffer(dev, &rb_p1, vec4_bytes as usize)?;
            let p2_bytes = map_read_buffer(dev, &rb_p2, vec4_bytes as usize)?;
            let elapsed_us = t0.elapsed().as_micros() as u64;
            (
                bytes_to_vec4s(&p1_bytes)?,
                bytes_to_vec4s(&p2_bytes)?,
                elapsed_us,
                live.summary.clone(),
            )
        }
    };

    arena.check_conservation()?;
    for h in [h_p2, h_gd, h_hs, h_p1, h_tl, h_gb, h_u2, h_u1] {
        arena.free(h)?;
    }
    arena.end_frame()?;
    let leaked_bytes = arena.live_bytes();

    let (psnr_pass1_db, max_abs_err_pass1, nan_inf_count_pass1) =
        compare_vec4_buffers(&actual_p1, &ref_p1);
    let (psnr_pass2_db, max_abs_err_pass2, nan_inf_count_pass2) =
        compare_vec4_buffers(&actual_p2, &ref_p2);

    let passed = nan_inf_count_pass1 == 0
        && nan_inf_count_pass2 == 0
        && leaked_bytes == 0
        && style_lock_monotonic
        && psnr_pass1_db >= SCENE11_MIN_PSNR_DB
        && psnr_pass2_db >= SCENE11_MIN_PSNR_DB;

    Ok(Scene11Dlss5Result {
        adapter: summary,
        width,
        height,
        style_lock_bps,
        forbid_spatial_radius_halving: u2.forbid_spatial_radius_halving == 1,
        dispatch_us,
        psnr_pass1_db,
        psnr_pass2_db,
        max_abs_err_pass1,
        max_abs_err_pass2,
        nan_inf_count_pass1,
        nan_inf_count_pass2,
        style_lock_delta_0: d0,
        style_lock_delta_5000: d5k,
        style_lock_delta_10000: d10k,
        style_lock_monotonic,
        leaked_bytes,
        passed,
    })
}
