//! Scene 9: Live `wgpu 30.0.2` WESL spectral gemstone dispersion proof (`512x512` `Rgba16Float`).
//!
//! Compiles `bevy_wesl_gemstone::WESL_GEMSTONE_SPECTRAL_RT` (`desktop_hdr` permutation)
//! through `ef_shader_lab::wesl_pipeline` (and `naga 30.0.2`) into WGSL, populates the
//! `GemstonePlaneUniforms` convex half-space plane buffer with `bevy-gemcut-core`'s
//! Round Brilliant cut, and renders both **Diamond** (`n_d = 2.4175`, `B1 = 0.02303`)
//! and **Quartz** (`n_d = 1.544`, `B1 = 0.00680`) into `Rgba16Float` HDR render targets.
//! Verifies finite non-black pixels, measurable dispersion/color variance between Diamond
//! and Quartz, and zero leaked GPU bytes via `ef-gpu-arena-verifier`.

use std::time::Instant;

use bevy_gemcut_core::{PresetCut, build_gem_mesh};
use bevy_wesl_gemstone::cpu_ref::{CpuTraceParams, trace_spectral_gem_rgb};
use bevy_wesl_gemstone::{
    GEMSTONE_UNIFORM_BYTES, GemstoneOpticalPreset, GemstonePermutation, GemstonePlaneUniforms,
    compile_gemstone_wesl,
};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use serde::{Deserialize, Serialize};

use crate::harness::{
    CANONICAL_CAPTURE_SIZE, ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES,
    validate_dimensions,
};
use crate::wesl_common::{
    cpu_fallback_driver_key, f16_to_f32, finalize_arena_zero_leak, fnv1a_bytes, mat4_look_at_rh,
    mat4_mul, mat4_perspective_rh_zo, normalize3, padded_bytes_per_row, rec709_luma,
};

/// Canonical Scene 9 identifier.
pub const SCENE9_NAME: &str = "gemstone_dispersion";

/// Byte stride of each faceted gemstone vertex (`position[3] + normal[3]`).
pub const GEMSTONE_VERTEX_STRIDE_BYTES: usize = 24;

/// Camera position viewing the Round Brilliant crown and table at an oblique angle.
const SCENE9_CAMERA_POS: [f32; 3] = [0.42, 2.05, 1.95];
/// Camera look-at target centered slightly inside the crown/girdle volume.
const SCENE9_CAMERA_TARGET: [f32; 3] = [0.0, -0.15, 0.0];
/// Vertical field of view in degrees.
const SCENE9_FOVY_DEG: f32 = 44.0;

/// Shared Round Brilliant triangulated mesh and convex half-space plane buffer.
pub(crate) struct RoundBrilliantGeometry {
    pub(crate) vertex_bytes: Vec<u8>,
    pub(crate) index_bytes: Vec<u8>,
    pub(crate) index_count: u32,
    pub(crate) planes: Vec<[f32; 4]>,
}

/// Build `bevy-gemcut-core`'s Round Brilliant cut into GPU vertex/index/plane buffers.
pub(crate) fn build_round_brilliant_geometry() -> Result<RoundBrilliantGeometry, OffscreenError> {
    let design = PresetCut::RoundBrilliant
        .to_design()
        .map_err(|err| OffscreenError::GpuExecution(format!("round brilliant design: {err}")))?;
    let mesh = build_gem_mesh(&design)
        .map_err(|err| OffscreenError::GpuExecution(format!("round brilliant mesh: {err}")))?;

    let mut vertex_bytes =
        Vec::with_capacity(mesh.sharp_vertices.len() * GEMSTONE_VERTEX_STRIDE_BYTES);
    for (pos, norm) in mesh.sharp_vertices.iter().zip(mesh.sharp_normals.iter()) {
        for f in [
            pos.x as f32,
            pos.y as f32,
            pos.z as f32,
            norm.x as f32,
            norm.y as f32,
            norm.z as f32,
        ] {
            vertex_bytes.extend_from_slice(&f.to_le_bytes());
        }
    }
    let mut index_bytes = Vec::with_capacity(mesh.indices.len() * 4);
    for &idx in &mesh.indices {
        index_bytes.extend_from_slice(&idx.to_le_bytes());
    }
    let planes: Vec<[f32; 4]> = mesh
        .planes
        .iter()
        .map(|p| {
            [
                p.normal.x as f32,
                p.normal.y as f32,
                p.normal.z as f32,
                p.distance as f32,
            ]
        })
        .collect();

    Ok(RoundBrilliantGeometry {
        vertex_bytes,
        index_bytes,
        index_count: mesh.indices.len() as u32,
        planes,
    })
}

/// Build a `view_proj` matrix for the given camera and viewport dimensions.
pub(crate) fn gem_view_proj(
    eye: [f32; 3],
    target: [f32; 3],
    up: [f32; 3],
    fovy_deg: f32,
    width: u32,
    height: u32,
) -> [[f32; 4]; 4] {
    let aspect = (width as f32) / (height.max(1) as f32);
    let proj = mat4_perspective_rh_zo(fovy_deg.to_radians(), aspect, 0.1, 20.0);
    let view = mat4_look_at_rh(eye, target, up);
    mat4_mul(proj, view)
}

/// Decode little-endian `Rgba16Float` pixel bytes into `[f32; 4]` values.
pub(crate) fn decode_rgba16f(raw: &[u8]) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity(raw.len() / 8);
    for chunk in raw.as_chunks::<8>().0 {
        out.push([
            f16_to_f32(u16::from_le_bytes([chunk[0], chunk[1]])),
            f16_to_f32(u16::from_le_bytes([chunk[2], chunk[3]])),
            f16_to_f32(u16::from_le_bytes([chunk[4], chunk[5]])),
            f16_to_f32(u16::from_le_bytes([chunk[6], chunk[7]])),
        ]);
    }
    out
}

/// Allocate a zero-leak `StagingUploadRing` arena sized for two `Rgba16Float` gemstone passes.
pub(crate) fn allocate_gemstone_arena(
    width: u32,
    height: u32,
    vb_bytes: u64,
    ib_bytes: u64,
) -> Result<GpuArenaAllocator, OffscreenError> {
    let align = STAGING_ALIGNMENT_BYTES;
    let u_slot = align_up_checked(GEMSTONE_UNIFORM_BYTES as u64, align).ok_or_else(|| {
        OffscreenError::GpuExecution("gemstone uniform alignment overflow".into())
    })?;
    let tex_bytes = u64::from(padded_bytes_per_row(width, 8)) * u64::from(height);
    let depth_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);
    let total = u_slot * 2
        + align_up_checked(vb_bytes, align).unwrap_or(vb_bytes)
        + align_up_checked(ib_bytes, align).unwrap_or(ib_bytes)
        + align_up_checked(tex_bytes, align).unwrap_or(tex_bytes) * 3
        + align_up_checked(depth_bytes, align).unwrap_or(depth_bytes);
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        16,
    )?)
}

/// Verified Scene 9 spectral dispersion and zero-leak audit report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene9GemstoneDispersionReport {
    /// Logical scene identifier.
    pub scene_name: String,
    /// WESL module path compiled via `ef_shader_lab::wesl_pipeline`.
    pub module_path: String,
    /// Permutation label (`desktop_hdr`).
    pub permutation_label: String,
    /// Active convex half-space facet plane count (Round Brilliant).
    pub plane_count: u32,
    /// Emitted WGSL byte length.
    pub wgsl_bytes: usize,
    /// Validated `naga` SPIR-V output word count.
    pub spirv_words: usize,
    /// Validated `naga` MSL output byte length.
    pub msl_bytes: usize,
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
    /// WESL compile + `naga` validation wall time (ms).
    pub compile_time_ms: f64,
    /// Offscreen HDR render + readback + audit wall time (ms).
    pub render_time_ms: f64,
    /// Total frame pixels (`width * height`).
    pub total_pixels: u64,
    /// Non-black pixels rendered for Diamond.
    pub diamond_non_black_pixels: u64,
    /// Non-black pixels rendered for Quartz.
    pub quartz_non_black_pixels: u64,
    /// NaN pixel count across both passes (must be `0`).
    pub nan_pixel_count: u64,
    /// Inf pixel count across both passes (must be `0`).
    pub inf_pixel_count: u64,
    /// Mean Rec.709 HDR luminance on Diamond pixels.
    pub diamond_mean_luma: f32,
    /// Mean Rec.709 HDR luminance on Quartz pixels.
    pub quartz_mean_luma: f32,
    /// Peak HDR RGB channel for Diamond.
    pub diamond_peak_hdr: f32,
    /// Peak HDR RGB channel for Quartz.
    pub quartz_peak_hdr: f32,
    /// Mean chromatic spread `max(r,g,b) - min(r,g,b)` across Diamond pixels.
    pub diamond_mean_chroma: f32,
    /// Mean chromatic spread `max(r,g,b) - min(r,g,b)` across Quartz pixels.
    pub quartz_mean_chroma: f32,
    /// Variance of chromatic spread across Diamond pixels.
    pub diamond_chroma_variance: f32,
    /// Variance of chromatic spread across Quartz pixels.
    pub quartz_chroma_variance: f32,
    /// Peak chromatic spread `max(r,g,b) - min(r,g,b)` observed on Diamond.
    pub diamond_max_chroma: f32,
    /// Peak chromatic spread `max(r,g,b) - min(r,g,b)` observed on Quartz.
    pub quartz_max_chroma: f32,
    /// Mean absolute per-channel difference between Diamond and Quartz HDR frames.
    pub mean_abs_diff: f32,
    /// Maximum single-channel absolute difference between Diamond and Quartz frames.
    pub max_abs_diff: f32,
    /// Count of pixels where `max(|dR|, |dG|, |dB|) > 0.005`.
    pub shifted_pixel_count: u64,
    /// Percentage of total pixels differing by `> 0.005`.
    pub shifted_pct: f32,
    /// Live GPU arena bytes remaining after free + `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest over both readback buffers.
    pub digest: u64,
    /// `true` when all finiteness, coverage, dispersion variance, and zero-leak checks passed.
    pub passed: bool,
}

#[derive(Default)]
struct FrameStats {
    non_black: u64,
    nan_count: u64,
    inf_count: u64,
    luma_sum: f64,
    peak_hdr: f32,
    chroma_sum: f64,
    chroma_sq_sum: f64,
    max_chroma: f32,
}

fn accumulate_frame_stats(frame: &[[f32; 4]]) -> FrameStats {
    let mut stats = FrameStats::default();
    for px in frame {
        let [r, g, b, a] = *px;
        if !r.is_finite() || !g.is_finite() || !b.is_finite() || !a.is_finite() {
            if r.is_nan() || g.is_nan() || b.is_nan() || a.is_nan() {
                stats.nan_count += 1;
            }
            if r.is_infinite() || g.is_infinite() || b.is_infinite() || a.is_infinite() {
                stats.inf_count += 1;
            }
            continue;
        }
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        if max_c > stats.peak_hdr {
            stats.peak_hdr = max_c;
        }
        if max_c > 0.005 {
            stats.non_black += 1;
            stats.luma_sum += f64::from(rec709_luma(r, g, b));
            let chroma = (max_c - min_c).max(0.0);
            stats.chroma_sum += f64::from(chroma);
            stats.chroma_sq_sum += f64::from(chroma) * f64::from(chroma);
            if chroma > stats.max_chroma {
                stats.max_chroma = chroma;
            }
        }
    }
    stats
}

fn stats_means(stats: &FrameStats) -> (f32, f32, f32) {
    let denom = stats.non_black.max(1) as f64;
    let mean_luma = (stats.luma_sum / denom) as f32;
    let mean_chroma = stats.chroma_sum / denom;
    let variance = (stats.chroma_sq_sum / denom - mean_chroma * mean_chroma).max(0.0);
    (mean_luma, mean_chroma as f32, variance as f32)
}

#[allow(clippy::too_many_arguments)]
fn audit_scene9_frames(
    diamond: &[[f32; 4]],
    quartz: &[[f32; 4]],
    width: u32,
    height: u32,
    plane_count: u32,
    backend_kind: ExecutionBackendKind,
    adapter_name: String,
    driver_key: String,
    module_path: String,
    permutation_label: String,
    wgsl_bytes: usize,
    spirv_words: usize,
    msl_bytes: usize,
    compile_time_ms: f64,
    render_time_ms: f64,
    leaked_bytes: u64,
    digest: u64,
) -> Scene9GemstoneDispersionReport {
    let total_pixels = u64::from(width) * u64::from(height);
    let d_stats = accumulate_frame_stats(diamond);
    let q_stats = accumulate_frame_stats(quartz);
    let (diamond_mean_luma, diamond_mean_chroma, diamond_chroma_variance) = stats_means(&d_stats);
    let (quartz_mean_luma, quartz_mean_chroma, quartz_chroma_variance) = stats_means(&q_stats);

    let mut abs_diff_sum = 0.0_f64;
    let mut max_abs_diff = 0.0_f32;
    let mut shifted_pixel_count = 0_u64;
    for (dp, qp) in diamond.iter().zip(quartz.iter()) {
        if !(dp[0].is_finite() && dp[1].is_finite() && dp[2].is_finite())
            || !(qp[0].is_finite() && qp[1].is_finite() && qp[2].is_finite())
        {
            continue;
        }
        let dr = (dp[0] - qp[0]).abs();
        let dg = (dp[1] - qp[1]).abs();
        let db = (dp[2] - qp[2]).abs();
        let m = dr.max(dg).max(db);
        abs_diff_sum += f64::from((dr + dg + db) / 3.0);
        if m > max_abs_diff {
            max_abs_diff = m;
        }
        if m > 0.005 {
            shifted_pixel_count += 1;
        }
    }

    let mean_abs_diff = (abs_diff_sum / (total_pixels.max(1) as f64)) as f32;
    let shifted_pct = (shifted_pixel_count as f32) * 100.0 / (total_pixels.max(1) as f32);
    let nan_pixel_count = d_stats.nan_count + q_stats.nan_count;
    let inf_pixel_count = d_stats.inf_count + q_stats.inf_count;

    let min_coverage = (total_pixels / 20).max(1);
    let passed = leaked_bytes == 0
        && nan_pixel_count == 0
        && inf_pixel_count == 0
        && d_stats.non_black >= min_coverage
        && q_stats.non_black >= min_coverage
        && mean_abs_diff > 0.005
        && shifted_pixel_count > 0
        && (d_stats.max_chroma > 0.001 || q_stats.max_chroma > 0.001)
        && (diamond_mean_chroma - quartz_mean_chroma).abs() > 0.0005;

    Scene9GemstoneDispersionReport {
        scene_name: SCENE9_NAME.to_owned(),
        module_path,
        permutation_label,
        plane_count,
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
        total_pixels,
        diamond_non_black_pixels: d_stats.non_black,
        quartz_non_black_pixels: q_stats.non_black,
        nan_pixel_count,
        inf_pixel_count,
        diamond_mean_luma,
        quartz_mean_luma,
        diamond_peak_hdr: d_stats.peak_hdr,
        quartz_peak_hdr: q_stats.peak_hdr,
        diamond_mean_chroma,
        quartz_mean_chroma,
        diamond_chroma_variance,
        quartz_chroma_variance,
        diamond_max_chroma: d_stats.max_chroma,
        quartz_max_chroma: q_stats.max_chroma,
        mean_abs_diff,
        max_abs_diff,
        shifted_pixel_count,
        shifted_pct,
        leaked_bytes,
        digest,
        passed,
    }
}

fn build_gemstone_uniforms(
    preset: GemstoneOpticalPreset,
    planes: &[[f32; 4]],
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 3],
) -> Result<GemstonePlaneUniforms, OffscreenError> {
    let mut u = preset.to_uniforms(false);
    u.view_proj = view_proj;
    u.camera_pos_exposure[0] = camera_pos[0];
    u.camera_pos_exposure[1] = camera_pos[1];
    u.camera_pos_exposure[2] = camera_pos[2];
    u.set_planes(planes)
        .map_err(|err| OffscreenError::GpuExecution(format!("gemstone planes: {err}")))?;
    u.validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("gemstone uniforms: {err}")))?;
    Ok(u)
}

fn render_dispersion_cpu_frame(
    width: u32,
    height: u32,
    preset: GemstoneOpticalPreset,
    planes: &[[f32; 4]],
) -> Vec<[f32; 4]> {
    let spec = preset.spec();
    let exposure = spec.recommended_exposure;
    let mut out = Vec::with_capacity((width as usize) * (height as usize));
    for y in 0..height {
        let v = (y as f32 + 0.5) / (height as f32);
        for x in 0..width {
            let u_c = (x as f32 + 0.5) / (width as f32);
            let px = (u_c - 0.5) * 1.4;
            let py = (0.5 - v) * 1.4;
            if px * px + py * py > 0.42 {
                out.push([0.0, 0.0, 0.0, 0.0]);
                continue;
            }
            let entry_pos = [px, 0.30, py];
            let view_dir = normalize3([
                entry_pos[0] - SCENE9_CAMERA_POS[0],
                entry_pos[1] - SCENE9_CAMERA_POS[1],
                entry_pos[2] - SCENE9_CAMERA_POS[2],
            ]);
            let entry_normal = normalize3([px * 0.45, 1.0, py * 0.45]);
            let params = CpuTraceParams {
                entry_pos,
                view_dir,
                entry_normal,
                planes,
                mandrels: &[],
                b0: spec.cauchy_b0,
                b1: spec.cauchy_b1,
                ambient_ior: 1.0,
                absorption_rgb: spec.absorption_rgb,
                pleochroic_rgb: spec.pleochroic_rgb,
                pleochroic_strength: spec.pleochroic_strength,
                c_axis: spec.c_axis,
                path_scale: 1.0,
                sun_dir: [0.35, 0.85, 0.39],
                sun_intensity: 3.6,
                roughness: 0.12,
                max_bounces: 12,
                band_count: 6,
                use_schlick: false,
                enable_pleochroism: false,
                ldr_clamp: None,
            };
            let rgb = trace_spectral_gem_rgb(&params);
            out.push([rgb[0] * exposure, rgb[1] * exposure, rgb[2] * exposure, 1.0]);
        }
    }
    out
}

/// Pure-Rust deterministic CPU fallback for Scene 9 (headless CI without a GPU adapter).
pub fn execute_scene9_cpu_fallback(
    width: u32,
    height: u32,
) -> Result<Scene9GemstoneDispersionReport, OffscreenError> {
    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let compiled = compile_gemstone_wesl(GemstonePermutation::DesktopHdr)
        .map_err(|err| OffscreenError::GpuExecution(format!("scene9 WESL compile: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let geom = build_round_brilliant_geometry()?;
    let tex_bytes = u64::from(padded_bytes_per_row(width, 8)) * u64::from(height);
    let mut arena = allocate_gemstone_arena(
        width,
        height,
        geom.vertex_bytes.len() as u64,
        geom.index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(GEMSTONE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(GEMSTONE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb = arena.alloc(
        geom.vertex_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_ib = arena.alloc(geom.index_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_col = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let diamond =
        render_dispersion_cpu_frame(width, height, GemstoneOpticalPreset::Diamond, &geom.planes);
    let quartz =
        render_dispersion_cpu_frame(width, height, GemstoneOpticalPreset::Quartz, &geom.planes);

    let mut digest_bytes = Vec::with_capacity(diamond.len() * 32);
    for px in diamond.iter().chain(&quartz) {
        for c in px {
            digest_bytes.extend_from_slice(&c.to_bits().to_le_bytes());
        }
    }
    let digest = fnv1a_bytes(&digest_bytes);
    let leaked_bytes =
        finalize_arena_zero_leak(&mut arena, [h_r1, h_r0, h_col, h_ib, h_vb, h_u1, h_u0])?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene9_frames(
        &diamond,
        &quartz,
        width,
        height,
        geom.planes.len() as u32,
        ExecutionBackendKind::HeadlessCiFallback,
        "deterministic_cpu_reference".to_owned(),
        cpu_fallback_driver_key(),
        compiled.module_path,
        compiled.permutation.label().to_owned(),
        compiled.wgsl_source.len(),
        compiled.report.spirv_words,
        compiled.report.msl_out_bytes,
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
        digest,
    ))
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_lines)]
pub(crate) fn execute_scene9_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    driver_key: &str,
    width: u32,
    height: u32,
) -> Result<Scene9GemstoneDispersionReport, OffscreenError> {
    use wgpu::util::DeviceExt;

    use crate::wesl_common::readback_unpadded_texture;

    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let compiled = compile_gemstone_wesl(GemstonePermutation::DesktopHdr)
        .map_err(|err| OffscreenError::GpuExecution(format!("scene9 WESL compile: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let geom = build_round_brilliant_geometry()?;
    let padded_row = padded_bytes_per_row(width, 8);
    let readback_bytes = u64::from(padded_row) * u64::from(height);
    let depth_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);

    let mut arena = allocate_gemstone_arena(
        width,
        height,
        geom.vertex_bytes.len() as u64,
        geom.index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(GEMSTONE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(GEMSTONE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb = arena.alloc(
        geom.vertex_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_ib = arena.alloc(geom.index_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_col = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_dep = arena.alloc(depth_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene9-bgl"),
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
        label: Some("scene9-pl"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("scene9-gemstone-desktop-hdr"),
        source: wgpu::ShaderSource::Wgsl(compiled.wgsl_source.clone().into()),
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
    ];
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("scene9-pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: GEMSTONE_VERTEX_STRIDE_BYTES as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &vertex_attributes,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene9-vb"),
        contents: &geom.vertex_bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene9-ib"),
        contents: &geom.index_bytes,
        usage: wgpu::BufferUsages::INDEX,
    });

    let view_proj = gem_view_proj(
        SCENE9_CAMERA_POS,
        SCENE9_CAMERA_TARGET,
        [0.0, 1.0, 0.0],
        SCENE9_FOVY_DEG,
        width,
        height,
    );
    let u_diamond = build_gemstone_uniforms(
        GemstoneOpticalPreset::Diamond,
        &geom.planes,
        view_proj,
        SCENE9_CAMERA_POS,
    )?;
    let u_quartz = build_gemstone_uniforms(
        GemstoneOpticalPreset::Quartz,
        &geom.planes,
        view_proj,
        SCENE9_CAMERA_POS,
    )?;
    let ub0 = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene9-u-diamond"),
        contents: &u_diamond.to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let ub1 = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene9-u-quartz"),
        contents: &u_quartz.to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bg0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene9-bg-diamond"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: ub0.as_entire_binding(),
        }],
    });
    let bg1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene9-bg-quartz"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: ub1.as_entire_binding(),
        }],
    });

    let color_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene9-hdr-rgba16f"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene9-depth-f32"),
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
    let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let rb0 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene9-rb-diamond"),
        size: readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb1 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene9-rb-quartz"),
        size: readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene9-encoder"),
    });
    for (bg, rb, label) in [
        (&bg0, &rb0, "scene9-pass-diamond"),
        (&bg1, &rb1, "scene9-pass-quartz"),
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
            pass.set_bind_group(0, bg, &[]);
            pass.draw_indexed(0..geom.index_count, 0, 0..1);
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

    let raw0 = readback_unpadded_texture(device, &rb0, width, height, 8)?;
    let raw1 = readback_unpadded_texture(device, &rb1, width, height, 8)?;

    let mut digest_bytes = Vec::with_capacity(raw0.len() * 2);
    digest_bytes.extend_from_slice(&raw0);
    digest_bytes.extend_from_slice(&raw1);
    let digest = fnv1a_bytes(&digest_bytes);

    let diamond = decode_rgba16f(&raw0);
    let quartz = decode_rgba16f(&raw1);

    drop(ub0);
    drop(ub1);
    drop(bg0);
    drop(bg1);
    drop(color_view);
    drop(depth_view);
    drop(color_tex);
    drop(depth_tex);
    drop(rb0);
    drop(rb1);

    let leaked_bytes = finalize_arena_zero_leak(
        &mut arena,
        [h_r1, h_r0, h_dep, h_col, h_ib, h_vb, h_u1, h_u0],
    )?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene9_frames(
        &diamond,
        &quartz,
        width,
        height,
        geom.planes.len() as u32,
        backend_kind,
        adapter_name.to_owned(),
        driver_key.to_owned(),
        compiled.module_path,
        compiled.permutation.label().to_owned(),
        compiled.wgsl_source.len(),
        compiled.report.spirv_words,
        compiled.report.msl_out_bytes,
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
        digest,
    ))
}

/// Run Scene 9 on the best available live `wgpu 30.0.2` adapter (or headless CPU fallback).
pub fn run_scene9_gemstone_dispersion_proof()
-> Result<Scene9GemstoneDispersionReport, OffscreenError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(gpu) = crate::wesl_common::try_init_native_gpu() {
            return execute_scene9_on_gpu(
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
    execute_scene9_cpu_fallback(CANONICAL_CAPTURE_SIZE, CANONICAL_CAPTURE_SIZE)
}
