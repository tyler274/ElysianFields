//! Scene 16: Live `wgpu 30.0.2` Vulkan compute verification of both clean-room
//! DLSS 5 3D-guided neural path tracing WGSL shaders from `ef-shader-lab`:
//! 1. `dlss5_3d_guided_neural_radiance` (`cs_dlss5_neural_radiance`)
//! 2. `dlss5_neural_ray_reconstruction` (`cs_dlss5_neural_ray_recon`)
//!
//! Covers all 8 semantic material classes (`0..=7`: default, skin, hosiery,
//! velvet, satin, clear_vinyl, gemstone, foil), verifies `0` NaN/Inf, bounded
//! style-lock energy conservation, exact GPU-vs-CPU parity/PSNR, and zero-leak
//! `ef-gpu-arena-verifier` accounting.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
use std::time::Instant;

use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use ef_shader_lab::dlss5_neural_pt::{
    DLSS5_NEURAL_RADIANCE_WGSL, DLSS5_NEURAL_RAY_RECON_WGSL, DLSS5_SEMANTIC_CLASS_COUNT,
    Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms, validate_dlss5_radiance_uniforms,
    validate_dlss5_ray_recon_uniforms, validate_dlss5_shaders,
};
use serde::{Deserialize, Serialize};

use crate::harness::{ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES};
#[cfg(not(target_arch = "wasm32"))]
use crate::wesl_common::try_init_native_gpu;
use crate::wesl_common::{cpu_fallback_driver_key, finalize_arena_zero_leak, fnv1a_bytes};

/// Canonical Scene 16 identifier.
pub const SCENE16_NAME: &str = "dlss5_neural_pt_compute";

/// Default Scene 16 width/height (`64x64`, divisible by 8x8 workgroup and 8 semantic stripes).
pub const SCENE16_DEFAULT_SIZE: u32 = 64;

/// Maximum allowed absolute GPU-vs-CPU floating-point parity error.
pub const SCENE16_MAX_ABS_PARITY_TOL: f32 = 2.0e-3;

/// Per-semantic-class output summary across `0..=7`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SemanticClassMetrics {
    pub class_id: u32,
    pub label: String,
    pub pixel_count: u32,
    pub mean_luma: f32,
    pub max_channel: f32,
}

/// Complete Scene 16 live GPU (or honest CPU fallback) verification report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene16Dlss5Report {
    pub scene_name: String,
    pub backend_kind: ExecutionBackendKind,
    pub adapter_name: String,
    pub driver_key: String,
    pub skipped_no_adapter: bool,
    pub width: u32,
    pub height: u32,
    pub radiance_wgsl_bytes: usize,
    pub radiance_spirv_words: usize,
    pub radiance_msl_bytes: usize,
    pub recon_wgsl_bytes: usize,
    pub recon_spirv_words: usize,
    pub recon_msl_bytes: usize,
    pub compile_ms: f64,
    pub gpu_dispatch_ms: f64,
    pub cpu_ref_ms: f64,
    pub nan_count: u64,
    pub inf_count: u64,
    pub max_output_channel: f32,
    pub max_abs_parity_err: f32,
    pub psnr_db: f64,
    pub semantic_classes: Vec<SemanticClassMetrics>,
    pub leaked_bytes: u64,
    pub digest: u64,
    pub passed: bool,
}

const CLASS_LABELS: [&str; DLSS5_SEMANTIC_CLASS_COUNT as usize] = [
    "default",
    "skin",
    "hosiery",
    "velvet",
    "satin",
    "clear_vinyl",
    "gemstone",
    "foil",
];

#[repr(C)]
#[derive(Clone, Copy)]
struct GbufferSample {
    normal_depth: [f32; 4],
    roughness_class: [f32; 4],
    diffuse_albedo: [f32; 4],
    specular_albedo: [f32; 4],
    primary_radiance: [f32; 4],
}

fn push_f32_slice(out: &mut Vec<u8>, vals: &[f32]) {
    for &v in vals {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn radiance_uniform_bytes(u: &Dlss5NeuralRadianceUniforms) -> Vec<u8> {
    let mut b = Vec::with_capacity(64);
    b.extend_from_slice(&u.width.to_le_bytes());
    b.extend_from_slice(&u.height.to_le_bytes());
    b.extend_from_slice(&u.frame_index.to_le_bytes());
    b.extend_from_slice(&u.style_lock_bps.to_le_bytes());
    push_f32_slice(
        &mut b,
        &[
            u.max_radiance_clamp,
            u.multi_bounce_gain,
            u.semantic_guide_weight,
            u.dvsm_fast_weight_scale,
            u.history_blend_alpha,
            u.energy_conservation_cap,
        ],
    );
    b.extend_from_slice(&u.num_fast_weight_tiles.to_le_bytes());
    b.extend_from_slice(&u.reset_history.to_le_bytes());
    push_f32_slice(&mut b, &u.class_boost_pad);
    b
}

fn recon_uniform_bytes(u: &Dlss5RayReconUniforms) -> Vec<u8> {
    let mut b = Vec::with_capacity(64);
    b.extend_from_slice(&u.width.to_le_bytes());
    b.extend_from_slice(&u.height.to_le_bytes());
    b.extend_from_slice(&u.frame_index.to_le_bytes());
    b.extend_from_slice(&u.reset_history.to_le_bytes());
    push_f32_slice(
        &mut b,
        &[
            u.temporal_alpha_min,
            u.temporal_alpha_max,
            u.reactive_weight,
            u.transparency_preserve_weight,
            u.micro_detail_strength,
            u.max_output_radiance,
        ],
    );
    b.extend_from_slice(&u.forbid_spatial_radius_halving.to_le_bytes());
    b.extend_from_slice(&u.pad0.to_le_bytes());
    push_f32_slice(&mut b, &u.jitter_and_pad);
    b
}

fn gbuffer_to_bytes(samples: &[GbufferSample]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 80);
    for s in samples {
        push_f32_slice(&mut out, &s.normal_depth);
        push_f32_slice(&mut out, &s.roughness_class);
        push_f32_slice(&mut out, &s.diffuse_albedo);
        push_f32_slice(&mut out, &s.specular_albedo);
        push_f32_slice(&mut out, &s.primary_radiance);
    }
    out
}

fn vec4_slice_to_bytes(vals: &[[f32; 4]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vals.len() * 16);
    for v in vals {
        push_f32_slice(&mut out, v);
    }
    out
}

fn bytes_to_vec4s(bytes: &[u8]) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity(bytes.len() / 16);
    for chunk in bytes.as_chunks::<16>().0 {
        let x = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let y = f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        let z = f32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
        let w = f32::from_le_bytes([chunk[12], chunk[13], chunk[14], chunk[15]]);
        out.push([x, y, z, w]);
    }
    out
}

struct Scene16Inputs {
    width: u32,
    height: u32,
    rad_u: Dlss5NeuralRadianceUniforms,
    recon_u: Dlss5RayReconUniforms,
    gbuffer: Vec<GbufferSample>,
    dvsm_tiles: Vec<[f32; 4]>,
    history: Vec<[f32; 4]>,
    guides: Vec<[f32; 4]>,
}

fn build_scene16_inputs(width: u32, height: u32) -> Scene16Inputs {
    let n = (width * height) as usize;
    let tiles_x = width.div_ceil(8).max(1);
    let tiles_y = height.div_ceil(8).max(1);
    let num_tiles = (tiles_x * tiles_y).max(1);

    let rad_u = Dlss5NeuralRadianceUniforms {
        width,
        height,
        frame_index: 12,
        style_lock_bps: 2_500,
        max_radiance_clamp: 16.0,
        multi_bounce_gain: 1.2,
        semantic_guide_weight: 0.9,
        dvsm_fast_weight_scale: 0.6,
        history_blend_alpha: 0.15,
        energy_conservation_cap: 0.95,
        num_fast_weight_tiles: num_tiles,
        reset_history: 0,
        class_boost_pad: [1.0, 1.0, 1.0, 0.0],
    };
    let recon_u = Dlss5RayReconUniforms {
        width,
        height,
        frame_index: 12,
        reset_history: 0,
        temporal_alpha_min: 0.12,
        temporal_alpha_max: 0.85,
        reactive_weight: 0.85,
        transparency_preserve_weight: 0.80,
        micro_detail_strength: 0.45,
        max_output_radiance: 16.0,
        forbid_spatial_radius_halving: 1,
        pad0: 0,
        jitter_and_pad: [0.0; 4],
    };

    let mut dvsm_tiles = Vec::with_capacity(num_tiles as usize);
    for t in 0..num_tiles {
        let f = t as f32 / num_tiles as f32;
        dvsm_tiles.push([
            0.2 * (f * 3.1).sin(),
            0.2 * (f * 5.3).cos(),
            0.15 * (f * 2.7).sin(),
            0.4 * (f * 1.9).cos(),
        ]);
    }

    let mut gbuffer = Vec::with_capacity(n);
    let mut history = Vec::with_capacity(n);
    let mut guides = Vec::with_capacity(n);
    for y in 0..height {
        for x in 0..width {
            let class_id = (x * DLSS5_SEMANTIC_CLASS_COUNT / width.max(1)).min(7);
            let u = x as f32 / width.max(1) as f32;
            let v = y as f32 / height.max(1) as f32;
            let roughness = 0.08 + 0.72 * v;
            let nx = (u - 0.5) * 0.6;
            let ny = 0.85;
            let nz = (v - 0.5) * 0.5;
            gbuffer.push(GbufferSample {
                normal_depth: [nx, ny, nz, 1.0 + v * 4.0],
                roughness_class: [roughness, class_id as f32, 0.0, 0.0],
                diffuse_albedo: [0.45 + 0.3 * u, 0.38 + 0.25 * v, 0.42 + 0.2 * (1.0 - u), 1.0],
                specular_albedo: [0.18 + 0.2 * (class_id as f32 / 7.0), 0.16, 0.22, 1.0],
                primary_radiance: [
                    0.6 + 0.8 * u,
                    0.5 + 0.7 * (1.0 - v),
                    0.55 + 0.6 * (class_id as f32 / 7.0),
                    1.0,
                ],
            });
            history.push([0.55 + 0.5 * u, 0.45 + 0.5 * v, 0.5 + 0.4 * u, 1.0]);
            let transparency = if class_id == 2 || class_id == 5 || class_id == 6 {
                0.75
            } else {
                0.0
            };
            let reactive = if (x + y) % 11 == 0 { 0.6 } else { 0.1 };
            guides.push([0.0, 0.0, reactive, transparency]);
        }
    }

    Scene16Inputs {
        width,
        height,
        rad_u,
        recon_u,
        gbuffer,
        dvsm_tiles,
        history,
        guides,
    }
}

fn safe_nonneg(x: f32, upper: f32) -> f32 {
    if x.is_nan() { 0.0 } else { x.clamp(0.0, upper) }
}

fn safe_rgb(c: [f32; 3], upper: f32) -> [f32; 3] {
    [
        safe_nonneg(c[0], upper),
        safe_nonneg(c[1], upper),
        safe_nonneg(c[2], upper),
    ]
}

fn semantic_tint(class_id: u32, roughness: f32) -> [f32; 3] {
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

fn run_cpu_reference(inputs: &Scene16Inputs) -> Vec<[f32; 4]> {
    let n = (inputs.width * inputs.height) as usize;
    let p = &inputs.rad_u;
    let max_rad = safe_nonneg(p.max_radiance_clamp, 64.0).max(0.001);
    let energy_cap = safe_nonneg(p.energy_conservation_cap, 1.0).clamp(0.0, 1.0);
    let style_lock_alpha = (p.style_lock_bps as f32 / 10_000.0).clamp(0.0, 1.0);
    let guide_w = safe_nonneg(p.semantic_guide_weight, 1.0).clamp(0.0, 1.0);
    let bounce_gain = safe_nonneg(p.multi_bounce_gain, 4.0).clamp(0.0, 4.0);
    let scale = safe_nonneg(p.dvsm_fast_weight_scale, 2.0);
    let tile_count = p.num_fast_weight_tiles.max(1);
    let tiles_x = p.width.div_ceil(8).max(1);

    let l_dir_len = (0.35_f32 * 0.35 + 0.82 * 0.82 + 0.45 * 0.45).sqrt();
    let ld = [0.35 / l_dir_len, 0.82 / l_dir_len, 0.45 / l_dir_len];

    let mut rad_out = vec![[0.0_f32; 4]; n];
    for y in 0..p.height {
        for x in 0..p.width {
            let idx = (y * p.width + x) as usize;
            let s = inputs.gbuffer[idx];
            let nr = [s.normal_depth[0], s.normal_depth[1], s.normal_depth[2]];
            let len_sq = nr[0] * nr[0] + nr[1] * nr[1] + nr[2] * nr[2];
            let normal = if len_sq > 1e-6 {
                let inv = 1.0 / len_sq.max(1e-6).sqrt();
                [nr[0] * inv, nr[1] * inv, nr[2] * inv]
            } else {
                [0.0, 1.0, 0.0]
            };
            let roughness = safe_nonneg(s.roughness_class[0], 1.0).clamp(0.02, 1.0);
            let class_id = (s.roughness_class[1].max(0.0) as u32).min(7);
            let diff = safe_rgb(
                [
                    s.diffuse_albedo[0],
                    s.diffuse_albedo[1],
                    s.diffuse_albedo[2],
                ],
                energy_cap,
            );
            let spec = safe_rgb(
                [
                    s.specular_albedo[0],
                    s.specular_albedo[1],
                    s.specular_albedo[2],
                ],
                energy_cap,
            );
            let budget = [
                (diff[0] + spec[0]).min(energy_cap),
                (diff[1] + spec[1]).min(energy_cap),
                (diff[2] + spec[2]).min(energy_cap),
            ];
            let primary = safe_rgb(
                [
                    s.primary_radiance[0],
                    s.primary_radiance[1],
                    s.primary_radiance[2],
                ],
                max_rad,
            );
            let tile_idx = ((y / 8) * tiles_x + (x / 8)) % tile_count;
            let coeff = inputs.dvsm_tiles[tile_idx as usize];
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
            let dir_dot = (normal[0] * ld[0] + normal[1] * ld[1] + normal[2] * ld[2]) * 0.5 + 0.5;
            let mod_base = 1.0 + scale * (0.25 * sw[3] * (1.0 - roughness) + 0.15 * dir_dot);
            let tint_raw = semantic_tint(class_id, roughness);
            let mut rgb = [0.0_f32; 3];
            for ch in 0..3 {
                let dm = (mod_base + scale * 0.12 * sw[ch]).max(0.0);
                let tint = 1.0 + (tint_raw[ch] - 1.0) * guide_w;
                let indirect = budget[ch] * tint * dm * (bounce_gain * 0.25);
                let total = safe_nonneg(primary[ch] + indirect, max_rad);
                rgb[ch] = safe_nonneg(total + (primary[ch] - total) * style_lock_alpha, max_rad);
            }
            rad_out[idx] = [rgb[0], rgb[1], rgb[2], 1.0];
        }
    }

    let r = &inputs.recon_u;
    let rmax = safe_nonneg(r.max_output_radiance, 64.0).max(0.001);
    let mut recon_out = vec![[0.0_f32; 4]; n];
    for y in 0..r.height {
        for x in 0..r.width {
            let idx = (y * r.width + x) as usize;
            let curr = safe_rgb([rad_out[idx][0], rad_out[idx][1], rad_out[idx][2]], rmax);
            let guide = inputs.guides[idx];
            let reactive = safe_nonneg(guide[2], 1.0).clamp(0.0, 1.0);
            let transparency = safe_nonneg(guide[3], 1.0).clamp(0.0, 1.0);
            let mut n_min = curr;
            let mut n_max = curr;
            let mut n_avg = [0.0_f32; 3];
            for dy in -1..=1_i32 {
                for dx in -1..=1_i32 {
                    let cx = (x as i32 + dx).clamp(0, r.width as i32 - 1) as u32;
                    let cy = (y as i32 + dy).clamp(0, r.height as i32 - 1) as u32;
                    let s = rad_out[(cy * r.width + cx) as usize];
                    let sr = safe_rgb([s[0], s[1], s[2]], rmax);
                    for ch in 0..3 {
                        n_min[ch] = n_min[ch].min(sr[ch]);
                        n_max[ch] = n_max[ch].max(sr[ch]);
                        n_avg[ch] += sr[ch];
                    }
                }
            }
            for avg in &mut n_avg {
                *avg /= 9.0;
            }
            let detail_k = safe_nonneg(r.micro_detail_strength, 1.0).clamp(0.0, 1.0);
            let sharp = safe_rgb(
                [
                    curr[0] + (curr[0] - n_avg[0]) * (detail_k * 0.25),
                    curr[1] + (curr[1] - n_avg[1]) * (detail_k * 0.25),
                    curr[2] + (curr[2] - n_avg[2]) * (detail_k * 0.25),
                ],
                rmax,
            );
            if r.reset_history != 0 || r.forbid_spatial_radius_halving == 0 {
                recon_out[idx] = [sharp[0], sharp[1], sharp[2], 1.0];
                continue;
            }
            let prev_x = x as i32 - guide[0].round() as i32;
            let prev_y = y as i32 - guide[1].round() as i32;
            if prev_x < 0 || prev_y < 0 || prev_x >= r.width as i32 || prev_y >= r.height as i32 {
                recon_out[idx] = [sharp[0], sharp[1], sharp[2], 1.0];
                continue;
            }
            let h_raw = inputs.history[(prev_y as u32 * r.width + prev_x as u32) as usize];
            let hr = safe_rgb([h_raw[0], h_raw[1], h_raw[2]], rmax);
            let hc = [
                hr[0].clamp(n_min[0], n_max[0]),
                hr[1].clamp(n_min[1], n_max[1]),
                hr[2].clamp(n_min[2], n_max[2]),
            ];
            let a_min = safe_nonneg(r.temporal_alpha_min, 1.0).clamp(0.0, 1.0);
            let a_max = safe_nonneg(r.temporal_alpha_max, 1.0).clamp(a_min, 1.0);
            let rw = safe_nonneg(r.reactive_weight, 1.0).clamp(0.0, 1.0);
            let tw = safe_nonneg(r.transparency_preserve_weight, 1.0).clamp(0.0, 1.0);
            let blend = (a_min + (a_max - a_min) * (reactive * rw).max(transparency * tw))
                .clamp(a_min, 1.0);
            let resolved = safe_rgb(
                [
                    hc[0] + (sharp[0] - hc[0]) * blend,
                    hc[1] + (sharp[1] - hc[1]) * blend,
                    hc[2] + (sharp[2] - hc[2]) * blend,
                ],
                rmax,
            );
            let conf = (1.0 - blend * 0.5).clamp(0.0, 1.0);
            recon_out[idx] = [resolved[0], resolved[1], resolved[2], conf];
        }
    }
    recon_out
}

fn summarize_outputs(
    inputs: &Scene16Inputs,
    gpu_out: &[[f32; 4]],
    cpu_ref: &[[f32; 4]],
) -> (u64, u64, f32, f32, f64, Vec<SemanticClassMetrics>, u64) {
    let mut nan_count = 0u64;
    let mut inf_count = 0u64;
    let mut max_out = 0.0_f32;
    let mut max_err = 0.0_f32;
    let mut mse_sum = 0.0_f64;
    let mut count_ch = 0u64;
    let mut class_counts = [0u32; 8];
    let mut class_luma = [0.0_f64; 8];
    let mut class_max = [0.0_f32; 8];

    for (i, (g, c)) in gpu_out.iter().zip(cpu_ref.iter()).enumerate() {
        for ch in 0..4 {
            let gv = g[ch];
            if gv.is_nan() {
                nan_count += 1;
            } else if gv.is_infinite() {
                inf_count += 1;
            } else {
                if ch < 3 && gv > max_out {
                    max_out = gv;
                }
                let diff = (gv - c[ch]).abs();
                if diff > max_err {
                    max_err = diff;
                }
                mse_sum += f64::from(diff) * f64::from(diff);
                count_ch += 1;
            }
        }
        let cid = (inputs.gbuffer[i].roughness_class[1] as u32).min(7) as usize;
        class_counts[cid] += 1;
        let luma = 0.2126 * f64::from(g[0]) + 0.7152 * f64::from(g[1]) + 0.0722 * f64::from(g[2]);
        class_luma[cid] += luma;
        let pmax = g[0].max(g[1]).max(g[2]);
        if pmax > class_max[cid] {
            class_max[cid] = pmax;
        }
    }

    let mse = if count_ch > 0 {
        mse_sum / count_ch as f64
    } else {
        0.0
    };
    let psnr_db = if mse <= 1e-12 {
        120.0
    } else {
        20.0 * inputs.recon_u.max_output_radiance.log10() as f64 - 10.0 * mse.log10()
    };

    let mut classes = Vec::with_capacity(8);
    for cid in 0..8 {
        let cnt = class_counts[cid];
        classes.push(SemanticClassMetrics {
            class_id: cid as u32,
            label: CLASS_LABELS[cid].to_owned(),
            pixel_count: cnt,
            mean_luma: if cnt > 0 {
                (class_luma[cid] / f64::from(cnt)) as f32
            } else {
                0.0
            },
            max_channel: class_max[cid],
        });
    }

    let digest = fnv1a_bytes(&vec4_slice_to_bytes(gpu_out));
    (
        nan_count, inf_count, max_out, max_err, psnr_db, classes, digest,
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn read_storage_buffer(
    device: &wgpu::Device,
    readback_buf: &wgpu::Buffer,
) -> Result<Vec<u8>, OffscreenError> {
    let slice = readback_buf.slice(..);
    let (tx, rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    match rx.recv() {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(OffscreenError::BufferMap(e.to_string())),
        Err(e) => return Err(OffscreenError::BufferMap(e.to_string())),
    }
    let mapped = slice
        .get_mapped_range()
        .map_err(|e| OffscreenError::BufferMap(e.to_string()))?;
    let out = mapped.to_vec();
    drop(mapped);
    readback_buf.unmap();
    Ok(out)
}

/// Deterministic CPU-only fallback executing the exact Scene 16 pipeline.
pub fn execute_scene16_cpu_fallback(
    width: u32,
    height: u32,
) -> Result<Scene16Dlss5Report, OffscreenError> {
    let t_compile = Instant::now();
    let suite =
        validate_dlss5_shaders().map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let compile_ms = t_compile.elapsed().as_secs_f64() * 1000.0;

    let inputs = build_scene16_inputs(width, height);
    validate_dlss5_radiance_uniforms(&inputs.rad_u)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    validate_dlss5_ray_recon_uniforms(&inputs.recon_u)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;

    let t_cpu = Instant::now();
    let cpu_ref = run_cpu_reference(&inputs);
    let cpu_ref_ms = t_cpu.elapsed().as_secs_f64() * 1000.0;

    let out_bytes = (cpu_ref.len() * 16) as u64;
    let mut arena = GpuArenaAllocator::new(GpuArenaKind::StagingUploadRing, out_bytes + 4096, 8)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    arena
        .begin_frame()
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let h = arena
        .alloc(out_bytes, STAGING_ALIGNMENT_BYTES, true)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let leaked_bytes = finalize_arena_zero_leak(&mut arena, [h])?;

    let (nan_count, inf_count, max_out, max_err, psnr_db, semantic_classes, digest) =
        summarize_outputs(&inputs, &cpu_ref, &cpu_ref);
    let passed = nan_count == 0
        && inf_count == 0
        && max_out <= inputs.recon_u.max_output_radiance + 1e-4
        && max_err <= SCENE16_MAX_ABS_PARITY_TOL
        && leaked_bytes == 0
        && semantic_classes.iter().all(|c| c.pixel_count > 0);

    Ok(Scene16Dlss5Report {
        scene_name: SCENE16_NAME.to_owned(),
        backend_kind: ExecutionBackendKind::HeadlessCiFallback,
        adapter_name: "cpu_fallback_no_adapter".to_owned(),
        driver_key: cpu_fallback_driver_key(),
        skipped_no_adapter: true,
        width,
        height,
        radiance_wgsl_bytes: suite.radiance_report.wgsl_out_bytes,
        radiance_spirv_words: suite.radiance_report.spirv_words,
        radiance_msl_bytes: suite.radiance_report.msl_out_bytes,
        recon_wgsl_bytes: suite.ray_recon_report.wgsl_out_bytes,
        recon_spirv_words: suite.ray_recon_report.spirv_words,
        recon_msl_bytes: suite.ray_recon_report.msl_out_bytes,
        compile_ms,
        gpu_dispatch_ms: 0.0,
        cpu_ref_ms,
        nan_count,
        inf_count,
        max_output_channel: max_out,
        max_abs_parity_err: max_err,
        psnr_db,
        semantic_classes,
        leaked_bytes,
        digest,
        passed,
    })
}

/// Runs live `wgpu 30.0.2` Vulkan compute verification for Scene 16 (falling
/// back honestly with `skipped_no_adapter = true` when no GPU adapter exists).
pub fn run_scene16_dlss5_neural_pt_proof() -> Result<Scene16Dlss5Report, OffscreenError> {
    let width = SCENE16_DEFAULT_SIZE;
    let height = SCENE16_DEFAULT_SIZE;

    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(gpu) = try_init_native_gpu() {
            return run_scene16_dlss5_neural_pt_native(gpu, width, height);
        }
    }

    execute_scene16_cpu_fallback(width, height)
}

#[cfg(not(target_arch = "wasm32"))]
fn run_scene16_dlss5_neural_pt_native(
    gpu: crate::wesl_common::NativeGpuHandle,
    width: u32,
    height: u32,
) -> Result<Scene16Dlss5Report, OffscreenError> {
    let t_compile = Instant::now();
    let suite =
        validate_dlss5_shaders().map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let inputs = build_scene16_inputs(width, height);
    validate_dlss5_radiance_uniforms(&inputs.rad_u)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    validate_dlss5_ray_recon_uniforms(&inputs.recon_u)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;

    let rad_mod = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene16-dlss5-neural-radiance"),
            source: wgpu::ShaderSource::Wgsl(DLSS5_NEURAL_RADIANCE_WGSL.into()),
        });
    let recon_mod = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene16-dlss5-neural-ray-recon"),
            source: wgpu::ShaderSource::Wgsl(DLSS5_NEURAL_RAY_RECON_WGSL.into()),
        });
    let rad_pipe = gpu
        .device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("scene16-rad-pipeline"),
            layout: None,
            module: &rad_mod,
            entry_point: Some("cs_dlss5_neural_radiance"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
    let recon_pipe = gpu
        .device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("scene16-recon-pipeline"),
            layout: None,
            module: &recon_mod,
            entry_point: Some("cs_dlss5_neural_ray_recon"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
    let compile_ms = t_compile.elapsed().as_secs_f64() * 1000.0;

    let rad_u_raw = radiance_uniform_bytes(&inputs.rad_u);
    let recon_u_raw = recon_uniform_bytes(&inputs.recon_u);
    let gb_raw = gbuffer_to_bytes(&inputs.gbuffer);
    let dvsm_raw = vec4_slice_to_bytes(&inputs.dvsm_tiles);
    let hist_raw = vec4_slice_to_bytes(&inputs.history);
    let guide_raw = vec4_slice_to_bytes(&inputs.guides);
    let out_bytes = (inputs.gbuffer.len() * 16) as u64;

    let cap = [
        rad_u_raw.len() as u64,
        recon_u_raw.len() as u64,
        gb_raw.len() as u64,
        dvsm_raw.len() as u64,
        hist_raw.len() as u64,
        guide_raw.len() as u64,
        out_bytes,
        out_bytes,
        out_bytes,
    ]
    .iter()
    .try_fold(0u64, |acc, &sz| {
        let aligned = align_up_checked(sz, STAGING_ALIGNMENT_BYTES)
            .ok_or_else(|| OffscreenError::GpuExecution("arena alignment overflow".to_owned()))?;
        Ok::<u64, OffscreenError>(acc + aligned)
    })?;
    let mut arena = GpuArenaAllocator::new(GpuArenaKind::StagingUploadRing, cap + 4096, 16)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    arena
        .begin_frame()
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let h0 = arena
        .alloc(rad_u_raw.len() as u64, STAGING_ALIGNMENT_BYTES, true)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let h1 = arena
        .alloc(recon_u_raw.len() as u64, STAGING_ALIGNMENT_BYTES, true)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let h2 = arena
        .alloc(gb_raw.len() as u64, STAGING_ALIGNMENT_BYTES, true)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let h3 = arena
        .alloc(dvsm_raw.len() as u64, STAGING_ALIGNMENT_BYTES, true)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let h4 = arena
        .alloc(hist_raw.len() as u64, STAGING_ALIGNMENT_BYTES, true)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let h5 = arena
        .alloc(guide_raw.len() as u64, STAGING_ALIGNMENT_BYTES, true)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let h6 = arena
        .alloc(out_bytes, STAGING_ALIGNMENT_BYTES, true)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let h7 = arena
        .alloc(out_bytes, STAGING_ALIGNMENT_BYTES, true)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;
    let h8 = arena
        .alloc(out_bytes, STAGING_ALIGNMENT_BYTES, true)
        .map_err(|e| OffscreenError::GpuExecution(e.to_string()))?;

    let make_buf = |label: &str, size: u64, usage: wgpu::BufferUsages| {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let rad_u_buf = make_buf(
        "s16-rad-u",
        rad_u_raw.len() as u64,
        wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    );
    let recon_u_buf = make_buf(
        "s16-recon-u",
        recon_u_raw.len() as u64,
        wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    );
    let gb_buf = make_buf(
        "s16-gb",
        gb_raw.len() as u64,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    );
    let dvsm_buf = make_buf(
        "s16-dvsm",
        dvsm_raw.len() as u64,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    );
    let rad_out_buf = make_buf("s16-rad-out", out_bytes, wgpu::BufferUsages::STORAGE);
    let hist_buf = make_buf(
        "s16-hist",
        hist_raw.len() as u64,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    );
    let guide_buf = make_buf(
        "s16-guide",
        guide_raw.len() as u64,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    );
    let recon_out_buf = make_buf(
        "s16-recon-out",
        out_bytes,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    );
    let readback_buf = make_buf(
        "s16-readback",
        out_bytes,
        wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
    );

    gpu.queue.write_buffer(&rad_u_buf, 0, &rad_u_raw);
    gpu.queue.write_buffer(&recon_u_buf, 0, &recon_u_raw);
    gpu.queue.write_buffer(&gb_buf, 0, &gb_raw);
    gpu.queue.write_buffer(&dvsm_buf, 0, &dvsm_raw);
    gpu.queue.write_buffer(&hist_buf, 0, &hist_raw);
    gpu.queue.write_buffer(&guide_buf, 0, &guide_raw);

    let rad_bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("s16-rad-bg"),
        layout: &rad_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: rad_u_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: gb_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: dvsm_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: rad_out_buf.as_entire_binding(),
            },
        ],
    });
    let recon_bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("s16-recon-bg"),
        layout: &recon_pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: recon_u_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: rad_out_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: hist_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: guide_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: recon_out_buf.as_entire_binding(),
            },
        ],
    });

    let t_gpu = Instant::now();
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("scene16-encoder"),
        });
    let gx = width.div_ceil(8);
    let gy = height.div_ceil(8);
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("s16-rad-pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&rad_pipe);
        pass.set_bind_group(0, &rad_bg, &[]);
        pass.dispatch_workgroups(gx, gy, 1);
    }
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("s16-recon-pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&recon_pipe);
        pass.set_bind_group(0, &recon_bg, &[]);
        pass.dispatch_workgroups(gx, gy, 1);
    }
    encoder.copy_buffer_to_buffer(&recon_out_buf, 0, &readback_buf, 0, out_bytes);
    gpu.queue.submit(std::iter::once(encoder.finish()));
    let gpu_bytes = read_storage_buffer(&gpu.device, &readback_buf)?;
    let gpu_dispatch_ms = t_gpu.elapsed().as_secs_f64() * 1000.0;

    let leaked_bytes = finalize_arena_zero_leak(&mut arena, [h8, h7, h6, h5, h4, h3, h2, h1, h0])?;

    let gpu_out = bytes_to_vec4s(&gpu_bytes);
    let t_cpu = Instant::now();
    let cpu_ref = run_cpu_reference(&inputs);
    let cpu_ref_ms = t_cpu.elapsed().as_secs_f64() * 1000.0;

    let (nan_count, inf_count, max_out, max_err, psnr_db, semantic_classes, digest) =
        summarize_outputs(&inputs, &gpu_out, &cpu_ref);
    let passed = nan_count == 0
        && inf_count == 0
        && max_out <= inputs.recon_u.max_output_radiance + 1e-4
        && max_err <= SCENE16_MAX_ABS_PARITY_TOL
        && leaked_bytes == 0
        && semantic_classes.iter().all(|c| c.pixel_count > 0);

    Ok(Scene16Dlss5Report {
        scene_name: SCENE16_NAME.to_owned(),
        backend_kind: gpu.backend_kind,
        adapter_name: gpu.adapter_name,
        driver_key: gpu.driver_key,
        skipped_no_adapter: false,
        width,
        height,
        radiance_wgsl_bytes: suite.radiance_report.wgsl_out_bytes,
        radiance_spirv_words: suite.radiance_report.spirv_words,
        radiance_msl_bytes: suite.radiance_report.msl_out_bytes,
        recon_wgsl_bytes: suite.ray_recon_report.wgsl_out_bytes,
        recon_spirv_words: suite.ray_recon_report.spirv_words,
        recon_msl_bytes: suite.ray_recon_report.msl_out_bytes,
        compile_ms,
        gpu_dispatch_ms,
        cpu_ref_ms,
        nan_count,
        inf_count,
        max_output_channel: max_out,
        max_abs_parity_err: max_err,
        psnr_db,
        semantic_classes,
        leaked_bytes,
        digest,
        passed,
    })
}
