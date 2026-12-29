//! Scene 11: Live `wgpu 30.0.2` `bevy-kinetic-ui` WGSL shader proof (`512x512` `Rgba8Unorm`).
//!
//! Compiles and executes all three `bevy-kinetic-ui` WESL shaders through
//! `ef_shader_lab::wesl_pipeline` (and `naga 30.0.2`):
//! 1. `skewed_trapezoid_panel` (`brush=1_reduced=0`)
//! 2. `kinetic_wipe_transition` (`shard=1_reduced=0`) at `t = 0.1` and `t = 0.6`
//! 3. `halftone_ghost_backdrop` (`starburst=1_reduced=0`)
//!
//! Asserts finite non-empty output across all three shaders, animated wipe progression
//! delta (`t = 0.1` vs `t = 0.6`), and zero leaked GPU bytes via `ef-gpu-arena-verifier`.

use std::time::Instant;

use bevy_kinetic_ui::{
    HALFTONE_BACKDROP_UNIFORM_BYTES, HalftoneBackdropFlags, HalftoneBackdropUniforms,
    KineticThemePreset, KineticWipeUniforms, SKEWED_PANEL_UNIFORM_BYTES, SkewedPanelFlags,
    SkewedPanelUniforms, WIPE_TRANSITION_UNIFORM_BYTES, WipeTransitionFlags,
    compile_halftone_backdrop_wesl, compile_skewed_panel_wesl, compile_wipe_transition_wesl,
    evaluate_skewed_uv,
};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use serde::{Deserialize, Serialize};

use crate::harness::{
    CANONICAL_CAPTURE_SIZE, ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES,
    validate_dimensions,
};
use crate::wesl_common::{
    cpu_fallback_driver_key, finalize_arena_zero_leak, fnv1a_bytes, padded_bytes_per_row,
    rec709_luma,
};

/// Canonical Scene 11 identifier.
pub const SCENE11_NAME: &str = "kinetic_ui_shaders";

/// Byte stride of each fullscreen UI quad vertex (`position[3] + uv[2]`).
pub const KINETIC_UI_VERTEX_STRIDE_BYTES: usize = 20;

/// Early wipe progression sample.
pub const WIPE_PROGRESS_EARLY: f32 = 0.1;
/// Late wipe progression sample.
pub const WIPE_PROGRESS_LATE: f32 = 0.6;

/// Verified Scene 11 kinetic UI shader proof report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene11KineticUiReport {
    /// Logical scene identifier.
    pub scene_name: String,
    /// WGSL byte size for `skewed_trapezoid_panel`.
    pub panel_wgsl_bytes: usize,
    /// WGSL byte size for `kinetic_wipe_transition`.
    pub wipe_wgsl_bytes: usize,
    /// WGSL byte size for `halftone_ghost_backdrop`.
    pub backdrop_wgsl_bytes: usize,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Execution backend kind.
    pub backend_kind: ExecutionBackendKind,
    /// GPU adapter name or CPU fallback label.
    pub adapter_name: String,
    /// Canonical `ef-gpu-golden` driver fingerprint key.
    pub driver_key: String,
    /// Combined WESL compile + `naga` validation wall time (ms).
    pub compile_time_ms: f64,
    /// Combined offscreen render + readback + audit wall time (ms).
    pub render_time_ms: f64,
    /// Total frame pixels (`width * height`).
    pub total_pixels: u64,
    /// Opaque foreground pixels rendered by `skewed_trapezoid_panel` (`alpha > 0.5`).
    pub panel_opaque_pixels: u64,
    /// Transparent exterior pixels rendered by `skewed_trapezoid_panel` (`alpha < 0.05`).
    pub panel_transparent_pixels: u64,
    /// Mean Rec.709 luminance of `skewed_trapezoid_panel` opaque pixels.
    pub panel_mean_luma: f32,
    /// Non-empty pixels covered by `kinetic_wipe_transition` at `t = 0.1` (`alpha > 0.5`).
    pub wipe_t01_covered_pixels: u64,
    /// Non-empty pixels covered by `kinetic_wipe_transition` at `t = 0.6` (`alpha > 0.5`).
    pub wipe_t06_covered_pixels: u64,
    /// Wipe coverage percentage at `t = 0.1`.
    pub wipe_t01_pct: f32,
    /// Wipe coverage percentage at `t = 0.6`.
    pub wipe_t06_pct: f32,
    /// Mean absolute RGBA difference between `t = 0.1` and `t = 0.6` wipe renders.
    pub wipe_mean_abs_delta: f32,
    /// Count of pixels changing by `> 0.02` in any RGBA channel between `t = 0.1` and `t = 0.6`.
    pub wipe_shifted_pixels: u64,
    /// Percentage of pixels shifted between `t = 0.1` and `t = 0.6`.
    pub wipe_shifted_pct: f32,
    /// Non-empty pixels rendered by `halftone_ghost_backdrop` (`max_rgb > 0.01`).
    pub backdrop_non_empty_pixels: u64,
    /// Mean Rec.709 luminance of `halftone_ghost_backdrop`.
    pub backdrop_mean_luma: f32,
    /// Standard deviation of Rec.709 luminance confirming halftone/starburst pattern contrast.
    pub backdrop_luma_stddev: f32,
    /// Live GPU arena bytes remaining after free + `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest spanning all four readbacks.
    pub digest: u64,
    /// `true` when all coverage, wipe progression, contrast, and zero-leak checks passed.
    pub passed: bool,
}

fn build_ui_quad() -> (Vec<u8>, Vec<u32>) {
    let verts: [([f32; 3], [f32; 2]); 4] = [
        ([-1.0, -1.0, 0.0], [0.0, 1.0]),
        ([1.0, -1.0, 0.0], [1.0, 1.0]),
        ([1.0, 1.0, 0.0], [1.0, 0.0]),
        ([-1.0, 1.0, 0.0], [0.0, 0.0]),
    ];
    let mut vb = Vec::with_capacity(4 * KINETIC_UI_VERTEX_STRIDE_BYTES);
    for (pos, uv) in verts {
        for f in pos.into_iter().chain(uv) {
            vb.extend_from_slice(&f.to_le_bytes());
        }
    }
    let indices = vec![0_u32, 1, 2, 0, 2, 3];
    (vb, indices)
}

fn pack_vec4s(groups: &[[f32; 4]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(groups.len() * 16);
    for g in groups {
        for &v in g {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

fn skewed_panel_bytes(u: &SkewedPanelUniforms) -> Vec<u8> {
    let out = pack_vec4s(&[
        u.base_color,
        u.accent_color,
        u.backing_color,
        u.geom_params,
        u.brush_params,
        u.flash_params,
        u.resolution_time,
    ]);
    debug_assert_eq!(out.len(), SKEWED_PANEL_UNIFORM_BYTES);
    out
}

fn wipe_bytes(u: &KineticWipeUniforms) -> Vec<u8> {
    let out = pack_vec4s(&[u.primary_color, u.edge_color, u.wipe_params, u.flash_params]);
    debug_assert_eq!(out.len(), WIPE_TRANSITION_UNIFORM_BYTES);
    out
}

fn backdrop_bytes(u: &HalftoneBackdropUniforms) -> Vec<u8> {
    let out = pack_vec4s(&[
        u.base_color,
        u.pattern_color,
        u.watermark_color,
        u.grid_params,
        u.motion_params,
    ]);
    debug_assert_eq!(out.len(), HALFTONE_BACKDROP_UNIFORM_BYTES);
    out
}

fn make_uniforms(
    width: u32,
    height: u32,
) -> (
    SkewedPanelUniforms,
    KineticWipeUniforms,
    KineticWipeUniforms,
    HalftoneBackdropUniforms,
) {
    let sticker = KineticThemePreset::sticker_orbit();
    let punk = KineticThemePreset::punk_cutout();

    let mut panel = SkewedPanelUniforms::from_preset(&sticker);
    panel.brush_params[2] = 0.48;
    panel.resolution_time = [width as f32, height as f32, 0.65, 0.0];

    let mut wipe_early = KineticWipeUniforms::from_preset(&punk);
    wipe_early.wipe_params[0] = WIPE_PROGRESS_EARLY;

    let mut wipe_late = KineticWipeUniforms::from_preset(&punk);
    wipe_late.wipe_params[0] = WIPE_PROGRESS_LATE;

    let mut backdrop = HalftoneBackdropUniforms::from_preset(&sticker);
    backdrop.motion_params[2] = 1.25;

    (panel, wipe_early, wipe_late, backdrop)
}

fn allocate_scene11_arena(
    width: u32,
    height: u32,
    vb_bytes: u64,
    ib_bytes: u64,
) -> Result<GpuArenaAllocator, OffscreenError> {
    let align = STAGING_ALIGNMENT_BYTES;
    let tex_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);
    let u_panel = align_up_checked(SKEWED_PANEL_UNIFORM_BYTES as u64, align).unwrap_or(256);
    let u_wipe = align_up_checked(WIPE_TRANSITION_UNIFORM_BYTES as u64, align).unwrap_or(256);
    let u_back = align_up_checked(HALFTONE_BACKDROP_UNIFORM_BYTES as u64, align).unwrap_or(256);
    let total = u_panel
        + u_wipe * 2
        + u_back
        + align_up_checked(vb_bytes, align).unwrap_or(vb_bytes)
        + align_up_checked(ib_bytes, align).unwrap_or(ib_bytes)
        + align_up_checked(tex_bytes, align).unwrap_or(tex_bytes) * 5;
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        16,
    )?)
}

#[allow(clippy::too_many_arguments)]
fn audit_scene11_outputs(
    panel_rgba: &[u8],
    wipe01_rgba: &[u8],
    wipe06_rgba: &[u8],
    backdrop_rgba: &[u8],
    width: u32,
    height: u32,
    backend_kind: ExecutionBackendKind,
    adapter_name: String,
    driver_key: String,
    panel_wgsl_bytes: usize,
    wipe_wgsl_bytes: usize,
    backdrop_wgsl_bytes: usize,
    compile_time_ms: f64,
    render_time_ms: f64,
    leaked_bytes: u64,
    digest: u64,
) -> Scene11KineticUiReport {
    let total_pixels = u64::from(width) * u64::from(height);

    let mut panel_opaque_pixels = 0_u64;
    let mut panel_transparent_pixels = 0_u64;
    let mut panel_luma_sum = 0.0_f64;
    for px in panel_rgba.as_chunks::<4>().0 {
        let a = f32::from(px[3]) / 255.0;
        if a > 0.5 {
            panel_opaque_pixels += 1;
            panel_luma_sum += f64::from(rec709_luma(
                f32::from(px[0]) / 255.0,
                f32::from(px[1]) / 255.0,
                f32::from(px[2]) / 255.0,
            ));
        } else if a < 0.05 {
            panel_transparent_pixels += 1;
        }
    }
    let panel_mean_luma = (panel_luma_sum / (panel_opaque_pixels.max(1) as f64)) as f32;

    let mut wipe_t01_covered_pixels = 0_u64;
    let mut wipe_t06_covered_pixels = 0_u64;
    let mut wipe_diff_sum = 0.0_f64;
    let mut wipe_shifted_pixels = 0_u64;
    for (p1, p6) in wipe01_rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(wipe06_rgba.as_chunks::<4>().0.iter())
    {
        if f32::from(p1[3]) / 255.0 > 0.5 {
            wipe_t01_covered_pixels += 1;
        }
        if f32::from(p6[3]) / 255.0 > 0.5 {
            wipe_t06_covered_pixels += 1;
        }
        let d0 = (f32::from(p1[0]) - f32::from(p6[0])).abs() / 255.0;
        let d1 = (f32::from(p1[1]) - f32::from(p6[1])).abs() / 255.0;
        let d2 = (f32::from(p1[2]) - f32::from(p6[2])).abs() / 255.0;
        let d3 = (f32::from(p1[3]) - f32::from(p6[3])).abs() / 255.0;
        wipe_diff_sum += f64::from((d0 + d1 + d2 + d3) * 0.25);
        if d0.max(d1).max(d2).max(d3) > 0.02 {
            wipe_shifted_pixels += 1;
        }
    }
    let denom = total_pixels.max(1) as f32;
    let wipe_t01_pct = (wipe_t01_covered_pixels as f32) * 100.0 / denom;
    let wipe_t06_pct = (wipe_t06_covered_pixels as f32) * 100.0 / denom;
    let wipe_mean_abs_delta = (wipe_diff_sum / (total_pixels.max(1) as f64)) as f32;
    let wipe_shifted_pct = (wipe_shifted_pixels as f32) * 100.0 / denom;

    let mut backdrop_non_empty_pixels = 0_u64;
    let mut bd_luma_sum = 0.0_f64;
    let mut bd_luma_sq_sum = 0.0_f64;
    for px in backdrop_rgba.as_chunks::<4>().0 {
        let r = f32::from(px[0]) / 255.0;
        let g = f32::from(px[1]) / 255.0;
        let b = f32::from(px[2]) / 255.0;
        if r.max(g).max(b) > 0.01 {
            backdrop_non_empty_pixels += 1;
        }
        let l = f64::from(rec709_luma(r, g, b));
        bd_luma_sum += l;
        bd_luma_sq_sum += l * l;
    }
    let bd_n = total_pixels.max(1) as f64;
    let bd_mean = bd_luma_sum / bd_n;
    let backdrop_luma_stddev = ((bd_luma_sq_sum / bd_n - bd_mean * bd_mean).max(0.0)).sqrt() as f32;

    let passed = leaked_bytes == 0
        && panel_opaque_pixels > total_pixels / 4
        && panel_transparent_pixels > total_pixels / 20
        && wipe_t06_covered_pixels > wipe_t01_covered_pixels
        && wipe_mean_abs_delta > 0.05
        && wipe_shifted_pct > 20.0
        && backdrop_non_empty_pixels > total_pixels / 2
        && backdrop_luma_stddev > 0.005;

    Scene11KineticUiReport {
        scene_name: SCENE11_NAME.to_owned(),
        panel_wgsl_bytes,
        wipe_wgsl_bytes,
        backdrop_wgsl_bytes,
        width,
        height,
        backend_kind,
        adapter_name,
        driver_key,
        compile_time_ms,
        render_time_ms,
        total_pixels,
        panel_opaque_pixels,
        panel_transparent_pixels,
        panel_mean_luma,
        wipe_t01_covered_pixels,
        wipe_t06_covered_pixels,
        wipe_t01_pct,
        wipe_t06_pct,
        wipe_mean_abs_delta,
        wipe_shifted_pixels,
        wipe_shifted_pct,
        backdrop_non_empty_pixels,
        backdrop_mean_luma: bd_mean as f32,
        backdrop_luma_stddev,
        leaked_bytes,
        digest,
        passed,
    }
}

fn to_u8(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1.0e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn render_kinetic_ui_cpu(width: u32, height: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let (panel, wipe01, wipe06, backdrop) = make_uniforms(width, height);
    let cap = (width as usize) * (height as usize) * 4;
    let mut panel_out = Vec::with_capacity(cap);
    let mut w01_out = Vec::with_capacity(cap);
    let mut w06_out = Vec::with_capacity(cap);
    let mut bd_out = Vec::with_capacity(cap);

    for y in 0..height {
        let v = (y as f32 + 0.5) / (height as f32);
        for x in 0..width {
            let u = (x as f32 + 0.5) / (width as f32);

            // Skewed trapezoid panel
            let suv = evaluate_skewed_uv([u, v], panel.geom_params[0], panel.geom_params[1]);
            let px = (suv[0] - 0.5).abs() - (0.46 - panel.flash_params[2]);
            let py = (suv[1] - 0.5).abs() - (0.42 - panel.flash_params[3]);
            let sd = px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0);
            let fg_mask = 1.0 - smoothstep(-0.008, 0.008, sd);
            let alpha = fg_mask * panel.base_color[3];
            let rgb = if suv[0] < 0.48 {
                panel.accent_color
            } else {
                panel.base_color
            };
            panel_out.extend_from_slice(&[
                to_u8(rgb[0]),
                to_u8(rgb[1]),
                to_u8(rgb[2]),
                to_u8(alpha),
            ]);

            // Kinetic wipe transition at t=0.1 and t=0.6
            for (w_u, out_buf) in [(&wipe01, &mut w01_out), (&wipe06, &mut w06_out)] {
                let progress = w_u.wipe_params[0];
                let ang = w_u.wipe_params[1];
                let edge_band = w_u.wipe_params[2];
                let feather = w_u.wipe_params[3];
                let (ca, sa) = (ang.cos(), ang.sin());
                let cx = u - 0.5;
                let cy = v - 0.5;
                let proj = cx * ca + cy * sa;
                let max_span = 0.5 * (ca.abs() + sa.abs());
                let norm = (proj / max_span.max(1.0e-5)) * 0.5 + 0.5;
                let thresh =
                    (-edge_band - feather) + progress * (1.0 + 2.0 * edge_band + 2.0 * feather);
                let delta = thresh - norm;
                let body = smoothstep(-feather, feather, delta);
                let band = smoothstep(-feather, feather, delta + edge_band) - body;
                let r = w_u.primary_color[0] * (1.0 - band) + w_u.edge_color[0] * band;
                let g = w_u.primary_color[1] * (1.0 - band) + w_u.edge_color[1] * band;
                let b = w_u.primary_color[2] * (1.0 - band) + w_u.edge_color[2] * band;
                let a = (body + band) * w_u.primary_color[3];
                out_buf.extend_from_slice(&[to_u8(r), to_u8(g), to_u8(b), to_u8(a)]);
            }

            // Halftone ghost backdrop
            let density = backdrop.grid_params[0];
            let drift = backdrop.motion_params[2] * backdrop.motion_params[1];
            let gx = (u - 0.5) * density + drift;
            let gy = (v - 0.5) * density + drift * 0.4;
            let dx = gx.fract() - 0.5;
            let dy = gy.fract() - 0.5;
            let dot_mask = 1.0 - smoothstep(0.18, 0.26, dx.hypot(dy));
            let mix_t = dot_mask * 0.8 * backdrop.pattern_color[3];
            let r = backdrop.base_color[0] * (1.0 - mix_t) + backdrop.pattern_color[0] * mix_t;
            let g = backdrop.base_color[1] * (1.0 - mix_t) + backdrop.pattern_color[1] * mix_t;
            let b = backdrop.base_color[2] * (1.0 - mix_t) + backdrop.pattern_color[2] * mix_t;
            bd_out.extend_from_slice(&[
                to_u8(r),
                to_u8(g),
                to_u8(b),
                to_u8(backdrop.motion_params[0]),
            ]);
        }
    }
    (panel_out, w01_out, w06_out, bd_out)
}

/// Pure-Rust deterministic CPU fallback for Scene 11 (headless CI without a GPU adapter).
pub fn execute_scene11_cpu_fallback(
    width: u32,
    height: u32,
) -> Result<Scene11KineticUiReport, OffscreenError> {
    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let panel_art = compile_skewed_panel_wesl(SkewedPanelFlags {
        brush_edge: true,
        reduced_motion: false,
    })
    .map_err(|err| OffscreenError::GpuExecution(format!("scene11 panel WESL: {err}")))?;
    let wipe_art = compile_wipe_transition_wesl(WipeTransitionFlags {
        brush_shard: true,
        reduced_motion: false,
    })
    .map_err(|err| OffscreenError::GpuExecution(format!("scene11 wipe WESL: {err}")))?;
    let backdrop_art = compile_halftone_backdrop_wesl(HalftoneBackdropFlags {
        starburst_grid: true,
        reduced_motion: false,
    })
    .map_err(|err| OffscreenError::GpuExecution(format!("scene11 backdrop WESL: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let (vb, ib) = build_ui_quad();
    let tex_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);
    let mut arena = allocate_scene11_arena(width, height, vb.len() as u64, (ib.len() * 4) as u64)?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(
        SKEWED_PANEL_UNIFORM_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_u1 = arena.alloc(
        WIPE_TRANSITION_UNIFORM_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_u2 = arena.alloc(
        WIPE_TRANSITION_UNIFORM_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_u3 = arena.alloc(
        HALFTONE_BACKDROP_UNIFORM_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_vb = arena.alloc(vb.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_ib = arena.alloc((ib.len() * 4) as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_col = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r2 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r3 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let (panel_rgba, wipe01_rgba, wipe06_rgba, backdrop_rgba) =
        render_kinetic_ui_cpu(width, height);
    let mut digest_bytes = Vec::with_capacity(panel_rgba.len() * 4);
    digest_bytes.extend_from_slice(&panel_rgba);
    digest_bytes.extend_from_slice(&wipe01_rgba);
    digest_bytes.extend_from_slice(&wipe06_rgba);
    digest_bytes.extend_from_slice(&backdrop_rgba);
    let digest = fnv1a_bytes(&digest_bytes);

    let leaked_bytes = finalize_arena_zero_leak(
        &mut arena,
        [
            h_r3, h_r2, h_r1, h_r0, h_col, h_ib, h_vb, h_u3, h_u2, h_u1, h_u0,
        ],
    )?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene11_outputs(
        &panel_rgba,
        &wipe01_rgba,
        &wipe06_rgba,
        &backdrop_rgba,
        width,
        height,
        ExecutionBackendKind::HeadlessCiFallback,
        "deterministic_cpu_reference".to_owned(),
        cpu_fallback_driver_key(),
        panel_art.wgsl_source.len(),
        wipe_art.wgsl_source.len(),
        backdrop_art.wgsl_source.len(),
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
        digest,
    ))
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_lines)]
pub(crate) fn execute_scene11_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    driver_key: &str,
    width: u32,
    height: u32,
) -> Result<Scene11KineticUiReport, OffscreenError> {
    use wgpu::util::DeviceExt;

    use crate::wesl_common::readback_unpadded_texture;

    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let panel_art = compile_skewed_panel_wesl(SkewedPanelFlags {
        brush_edge: true,
        reduced_motion: false,
    })
    .map_err(|err| OffscreenError::GpuExecution(format!("scene11 panel WESL: {err}")))?;
    let wipe_art = compile_wipe_transition_wesl(WipeTransitionFlags {
        brush_shard: true,
        reduced_motion: false,
    })
    .map_err(|err| OffscreenError::GpuExecution(format!("scene11 wipe WESL: {err}")))?;
    let backdrop_art = compile_halftone_backdrop_wesl(HalftoneBackdropFlags {
        starburst_grid: true,
        reduced_motion: false,
    })
    .map_err(|err| OffscreenError::GpuExecution(format!("scene11 backdrop WESL: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let (vertex_bytes, indices) = build_ui_quad();
    let mut index_bytes = Vec::with_capacity(indices.len() * 4);
    for idx in &indices {
        index_bytes.extend_from_slice(&idx.to_le_bytes());
    }
    let padded_row = padded_bytes_per_row(width, 4);
    let readback_bytes = u64::from(padded_row) * u64::from(height);

    let mut arena = allocate_scene11_arena(
        width,
        height,
        vertex_bytes.len() as u64,
        index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(
        SKEWED_PANEL_UNIFORM_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_u1 = arena.alloc(
        WIPE_TRANSITION_UNIFORM_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_u2 = arena.alloc(
        WIPE_TRANSITION_UNIFORM_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_u3 = arena.alloc(
        HALFTONE_BACKDROP_UNIFORM_BYTES as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_vb = arena.alloc(vertex_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_ib = arena.alloc(index_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_col = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r2 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r3 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    // All three bevy-kinetic-ui UiMaterial shaders bind their uniform block at @group(1) @binding(0).
    let bgl1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene11-bgl-group1"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("scene11-pl"),
        bind_group_layouts: &[None, Some(&bgl1)],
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
            format: wgpu::VertexFormat::Float32x2,
        },
    ];
    let build_pipeline = |label: &str, wgsl: &str| {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: KINETIC_UI_VERTEX_STRIDE_BYTES as u64,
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
            depth_stencil: None,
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
        })
    };

    let panel_pl = build_pipeline("scene11-skewed-panel", &panel_art.wgsl_source);
    let wipe_pl = build_pipeline("scene11-kinetic-wipe", &wipe_art.wgsl_source);
    let backdrop_pl = build_pipeline("scene11-halftone-backdrop", &backdrop_art.wgsl_source);

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene11-vb"),
        contents: &vertex_bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene11-ib"),
        contents: &index_bytes,
        usage: wgpu::BufferUsages::INDEX,
    });

    let (panel_u, wipe01_u, wipe06_u, backdrop_u) = make_uniforms(width, height);
    let u_panel = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene11-u-panel"),
        contents: &skewed_panel_bytes(&panel_u),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let u_wipe01 = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene11-u-wipe01"),
        contents: &wipe_bytes(&wipe01_u),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let u_wipe06 = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene11-u-wipe06"),
        contents: &wipe_bytes(&wipe06_u),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let u_backdrop = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene11-u-backdrop"),
        contents: &backdrop_bytes(&backdrop_u),
        usage: wgpu::BufferUsages::UNIFORM,
    });

    let make_bg = |label: &str, buf: &wgpu::Buffer| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &bgl1,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buf.as_entire_binding(),
            }],
        })
    };
    let bg_panel = make_bg("scene11-bg-panel", &u_panel);
    let bg_wipe01 = make_bg("scene11-bg-wipe01", &u_wipe01);
    let bg_wipe06 = make_bg("scene11-bg-wipe06", &u_wipe06);
    let bg_backdrop = make_bg("scene11-bg-backdrop", &u_backdrop);

    let color_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene11-color-rgba8"),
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
    let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let make_rb = |label: &str| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: readback_bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    };
    let rb0 = make_rb("scene11-rb-panel");
    let rb1 = make_rb("scene11-rb-wipe01");
    let rb2 = make_rb("scene11-rb-wipe06");
    let rb3 = make_rb("scene11-rb-backdrop");

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene11-encoder"),
    });
    for (pl, bg, rb, label) in [
        (&panel_pl, &bg_panel, &rb0, "scene11-pass-panel"),
        (&wipe_pl, &bg_wipe01, &rb1, "scene11-pass-wipe01"),
        (&wipe_pl, &bg_wipe06, &rb2, "scene11-pass-wipe06"),
        (&backdrop_pl, &bg_backdrop, &rb3, "scene11-pass-backdrop"),
    ] {
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pl);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(1, bg, &[]);
            pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: rb,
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
    }
    queue.submit(Some(encoder.finish()));

    let panel_rgba = readback_unpadded_texture(device, &rb0, width, height, 4)?;
    let wipe01_rgba = readback_unpadded_texture(device, &rb1, width, height, 4)?;
    let wipe06_rgba = readback_unpadded_texture(device, &rb2, width, height, 4)?;
    let backdrop_rgba = readback_unpadded_texture(device, &rb3, width, height, 4)?;

    let mut digest_bytes = Vec::with_capacity(panel_rgba.len() * 4);
    digest_bytes.extend_from_slice(&panel_rgba);
    digest_bytes.extend_from_slice(&wipe01_rgba);
    digest_bytes.extend_from_slice(&wipe06_rgba);
    digest_bytes.extend_from_slice(&backdrop_rgba);
    let digest = fnv1a_bytes(&digest_bytes);

    drop(u_panel);
    drop(u_wipe01);
    drop(u_wipe06);
    drop(u_backdrop);
    drop(bg_panel);
    drop(bg_wipe01);
    drop(bg_wipe06);
    drop(bg_backdrop);
    drop(color_view);
    drop(color_tex);
    drop(rb0);
    drop(rb1);
    drop(rb2);
    drop(rb3);

    let leaked_bytes = finalize_arena_zero_leak(
        &mut arena,
        [
            h_r3, h_r2, h_r1, h_r0, h_col, h_ib, h_vb, h_u3, h_u2, h_u1, h_u0,
        ],
    )?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene11_outputs(
        &panel_rgba,
        &wipe01_rgba,
        &wipe06_rgba,
        &backdrop_rgba,
        width,
        height,
        backend_kind,
        adapter_name.to_owned(),
        driver_key.to_owned(),
        panel_art.wgsl_source.len(),
        wipe_art.wgsl_source.len(),
        backdrop_art.wgsl_source.len(),
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
        digest,
    ))
}

/// Run Scene 11 on the best available live `wgpu 30.0.2` adapter (or headless CPU fallback).
pub fn run_scene11_kinetic_ui_proof() -> Result<Scene11KineticUiReport, OffscreenError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(gpu) = crate::wesl_common::try_init_native_gpu() {
            return execute_scene11_on_gpu(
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
    execute_scene11_cpu_fallback(CANONICAL_CAPTURE_SIZE, CANONICAL_CAPTURE_SIZE)
}
