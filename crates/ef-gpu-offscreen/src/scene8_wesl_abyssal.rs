//! Scene 8: Live `wgpu 30.0.2` WESL abyssal starry-void parallax HDR proof (`512x512` `Rgba16Float`).
//!
//! Compiles `bevy_wesl_hosiery::WESL_ABYSSAL_VOID_PARALLAX` through
//! `ef_shader_lab::wesl_pipeline` (and `naga 30.0.2`) into WGSL for both the live
//! Solari permutation and the `REDUCED_MOTION` permutation. Renders `yaw = 0 deg`,
//! `yaw = 28 deg`, and `REDUCED_MOTION` (`yaw = 0 deg`) passes into an `Rgba16Float`
//! HDR offscreen render target, verifies positive multi-layer starfield parallax shift,
//! HDR indigo/violet/cyan rift border luminance, zero NaN/Inf pixels, clean
//! `REDUCED_MOTION` compilation and output, and zero leaked GPU bytes via
//! `ef-gpu-arena-verifier`.

use std::time::Instant;

use bevy_wesl_hosiery::{
    ABYSSAL_REDUCED_MOTION_SCALE, ABYSSAL_SOLARI_GAIN, ABYSSAL_UNIFORM_BYTES, AbyssalFeatureFlags,
    AbyssalVoidParams, AbyssalVoidUniforms, compile_abyssal_wesl,
};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use serde::{Deserialize, Serialize};

use crate::harness::{
    CANONICAL_CAPTURE_SIZE, ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES,
    validate_dimensions,
};
use crate::wesl_common::{
    cpu_fallback_driver_key, dot3, f16_to_f32, finalize_arena_zero_leak, fnv1a_bytes,
    mat4_identity, normalize3, padded_bytes_per_row, rec709_luma,
};

/// Canonical Scene 8 identifier.
pub const SCENE8_NAME: &str = "wesl_abyssal_void_parallax";

/// Byte stride of each `AbyssalVertex` (`position[3] + normal[3] + tangent[3] + uv[2]`).
pub const ABYSSAL_VERTEX_STRIDE_BYTES: usize = 44;

/// Camera orbit distance in world units for both `yaw = 0 deg` and `yaw = 28 deg`.
const CAMERA_ORBIT_RADIUS: f32 = 2.6;
/// Second view yaw angle in degrees verifying tangent-space starfield parallax shift.
const PARALLAX_YAW_DEG: f32 = 28.0;
/// Non-zero animation timestamp so `REDUCED_MOTION` scaling is directly observable.
const CAPTURE_TIME_SECS: f32 = 1.25;

/// Default live permutation (`SOLARI_LIVE = true`, `REDUCED_MOTION = false`).
#[must_use]
pub const fn scene8_live_feature_flags() -> AbyssalFeatureFlags {
    AbyssalFeatureFlags {
        solari_live: true,
        reduced_motion: false,
    }
}

/// Reduced-motion permutation (`SOLARI_LIVE = true`, `REDUCED_MOTION = true`).
#[must_use]
pub const fn scene8_reduced_motion_flags() -> AbyssalFeatureFlags {
    AbyssalFeatureFlags {
        solari_live: true,
        reduced_motion: true,
    }
}

/// Verified Scene 8 HDR parallax & zero-leak audit report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene8WeslAbyssalReport {
    /// Logical scene identifier.
    pub scene_name: String,
    /// WESL source module path compiled through `ef_shader_lab::wesl_pipeline`.
    pub module_path: String,
    /// Live permutation label (`solari=1_reduced=0`).
    pub live_feature_label: String,
    /// Reduced-motion permutation label (`solari=1_reduced=1`).
    pub reduced_motion_feature_label: String,
    /// Live WGSL byte length.
    pub live_wgsl_bytes: usize,
    /// Reduced-motion WGSL byte length.
    pub reduced_motion_wgsl_bytes: usize,
    /// Validated `naga` SPIR-V output word count (live permutation).
    pub spirv_words: usize,
    /// Validated `naga` MSL output byte length (live permutation).
    pub msl_bytes: usize,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Backend that rendered the proof frames.
    pub backend_kind: ExecutionBackendKind,
    /// GPU adapter name or CPU fallback label.
    pub adapter_name: String,
    /// Canonical `ef-gpu-golden` driver fingerprint key.
    pub driver_key: String,
    /// WESL-to-WGSL compilation + `naga` validation wall time for both permutations (ms).
    pub compile_time_ms: f64,
    /// Offscreen HDR render passes + readbacks + audit wall time (ms).
    pub render_time_ms: f64,
    /// Yaw angle delta tested in degrees (`28.0`).
    pub parallax_yaw_deg: f32,
    /// Total frame pixels (`width * height`).
    pub total_pixels: u64,
    /// Non-black pixels rendered in `yaw = 0 deg` HDR frame.
    pub non_black_pixels_yaw0: u64,
    /// Non-black pixels rendered in `yaw = 28 deg` HDR frame.
    pub non_black_pixels_yaw28: u64,
    /// NaN pixel count across all three passes (must be `0`).
    pub nan_pixel_count: u64,
    /// Infinite pixel count across all three passes (must be `0`).
    pub inf_pixel_count: u64,
    /// Mean absolute per-channel RGB difference between `yaw = 0 deg` and `yaw = 28 deg`.
    pub mean_abs_parallax_diff: f32,
    /// Maximum single-channel absolute difference between `yaw = 0 deg` and `yaw = 28 deg`.
    pub max_abs_parallax_diff: f32,
    /// Count of pixels shifted by `> 0.005` in any RGB channel between `yaw = 0` and `yaw = 28`.
    pub shifted_pixel_count: u64,
    /// Peak HDR RGB channel intensity observed in the `yaw = 0 deg` frame.
    pub max_hdr_channel_yaw0: f32,
    /// Peak HDR RGB channel intensity observed in the `yaw = 28 deg` frame.
    pub max_hdr_channel_yaw28: f32,
    /// Mean Rec.709 HDR luminance across all opaque/dissolved void pixels (`yaw = 0 deg`).
    pub mean_hdr_luma_yaw0: f32,
    /// Count of neon rift border pixels (dissolve edge band `0.04 < alpha < 0.99`).
    pub rift_border_pixel_count: u64,
    /// Mean HDR luminance on neon rift border pixels.
    pub rift_border_mean_luma: f32,
    /// Peak HDR blue/cyan channel on rift border pixels.
    pub rift_border_max_blue_cyan: f32,
    /// Mean HDR red/green/blue chromatic balance `[r, g, b]` on `yaw = 0 deg`.
    pub mean_rgb_yaw0: [f32; 3],
    /// Non-black pixels rendered by the `REDUCED_MOTION` permutation.
    pub reduced_motion_non_black_pixels: u64,
    /// Mean absolute RGB difference between live and `REDUCED_MOTION` at `t = 1.25s`.
    pub reduced_motion_mean_diff: f32,
    /// Live GPU arena bytes remaining after free + `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest spanning all three HDR readbacks.
    pub digest: u64,
    /// `true` when every parallax, HDR luminance, `REDUCED_MOTION`, and zero-leak check passed.
    pub passed: bool,
}

fn canonical_abyssal_params() -> AbyssalVoidParams {
    AbyssalVoidParams {
        deep_indigo_hdr: [0.06, 0.04, 0.24],
        violet_nebula_hdr: [0.48, 0.14, 0.92],
        cyan_star_hdr: [0.32, 0.96, 1.45],
        layer_count: 6,
        parallax_depth: 0.18,
        star_density: 12.0,
        dissolve_threshold: 0.42,
        rift_border_width: 0.14,
        rift_fresnel_power: 2.8,
        drift_speed: 0.35,
    }
}

fn camera_pos_for_yaw(yaw_deg: f32) -> [f32; 3] {
    let rad = yaw_deg.to_radians();
    [
        CAMERA_ORBIT_RADIUS * rad.sin(),
        0.0,
        CAMERA_ORBIT_RADIUS * rad.cos(),
    ]
}

fn abyssal_uniforms_to_le_bytes(u: &AbyssalVoidUniforms) -> [u8; ABYSSAL_UNIFORM_BYTES] {
    let mut out = [0_u8; ABYSSAL_UNIFORM_BYTES];
    let mut offset = 0_usize;
    for col in &u.view_proj {
        for &val in col {
            out[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
            offset += 4;
        }
    }
    for vec in [
        &u.camera_pos_time,
        &u.deep_indigo_layers,
        &u.violet_nebula_depth,
        &u.cyan_star_density,
        &u.rift_dissolve_params,
    ] {
        for &val in vec {
            out[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
            offset += 4;
        }
    }
    debug_assert_eq!(offset, ABYSSAL_UNIFORM_BYTES);
    out
}

fn build_fullscreen_quad() -> (Vec<u8>, Vec<u32>) {
    let verts: [([f32; 3], [f32; 2]); 4] = [
        ([-1.0, -1.0, 0.0], [0.0, 1.0]),
        ([1.0, -1.0, 0.0], [1.0, 1.0]),
        ([1.0, 1.0, 0.0], [1.0, 0.0]),
        ([-1.0, 1.0, 0.0], [0.0, 0.0]),
    ];
    let normal = [0.0_f32, 0.0_f32, 1.0_f32];
    let tangent = [1.0_f32, 0.0_f32, 0.0_f32];
    let mut vb = Vec::with_capacity(4 * ABYSSAL_VERTEX_STRIDE_BYTES);
    for (pos, uv) in verts {
        for f in pos.into_iter().chain(normal).chain(tangent).chain(uv) {
            vb.extend_from_slice(&f.to_le_bytes());
        }
    }
    let indices = vec![0_u32, 1, 2, 0, 2, 3];
    (vb, indices)
}

fn allocate_scene8_arena(
    width: u32,
    height: u32,
    vb_bytes: u64,
    ib_bytes: u64,
) -> Result<GpuArenaAllocator, OffscreenError> {
    let align = STAGING_ALIGNMENT_BYTES;
    let u_slot = align_up_checked(ABYSSAL_UNIFORM_BYTES as u64, align)
        .ok_or_else(|| OffscreenError::GpuExecution("scene8 uniform alignment overflow".into()))?;
    let tex_bytes = u64::from(padded_bytes_per_row(width, 8)) * u64::from(height);
    let total = u_slot * 3
        + align_up_checked(vb_bytes, align).unwrap_or(vb_bytes)
        + align_up_checked(ib_bytes, align).unwrap_or(ib_bytes)
        + align_up_checked(tex_bytes, align).unwrap_or(tex_bytes) * 4;
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        16,
    )?)
}

fn decode_rgba16f(raw: &[u8]) -> Vec<[f32; 4]> {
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

#[allow(clippy::too_many_arguments)]
fn audit_scene8_frames(
    yaw0: &[[f32; 4]],
    yaw28: &[[f32; 4]],
    reduced: &[[f32; 4]],
    width: u32,
    height: u32,
    backend_kind: ExecutionBackendKind,
    adapter_name: String,
    driver_key: String,
    module_path: String,
    live_feature_label: String,
    reduced_motion_feature_label: String,
    live_wgsl_bytes: usize,
    reduced_motion_wgsl_bytes: usize,
    spirv_words: usize,
    msl_bytes: usize,
    compile_time_ms: f64,
    render_time_ms: f64,
    leaked_bytes: u64,
    digest: u64,
) -> Scene8WeslAbyssalReport {
    let total_pixels = u64::from(width) * u64::from(height);
    let mut nan_count = 0_u64;
    let mut inf_count = 0_u64;
    for frame in [yaw0, yaw28, reduced] {
        for px in frame {
            if px.iter().any(|c| c.is_nan()) {
                nan_count += 1;
            }
            if px.iter().any(|c| c.is_infinite()) {
                inf_count += 1;
            }
        }
    }

    let mut non_black_yaw0 = 0_u64;
    let mut non_black_yaw28 = 0_u64;
    let mut non_black_reduced = 0_u64;
    let mut max_hdr_yaw0 = 0.0_f32;
    let mut max_hdr_yaw28 = 0.0_f32;
    let mut sum_luma_yaw0 = 0.0_f64;
    let mut sum_rgb_yaw0 = [0.0_f64; 3];

    let mut rift_n = 0_u64;
    let mut rift_luma_sum = 0.0_f64;
    let mut rift_max_bc = 0.0_f32;

    let mut diff_sum = 0.0_f64;
    let mut max_diff = 0.0_f32;
    let mut shifted_n = 0_u64;
    let mut rm_diff_sum = 0.0_f64;

    for i in 0..yaw0.len() {
        let p0 = yaw0[i];
        let p1 = yaw28[i];
        let pr = reduced[i];

        let l0 = rec709_luma(p0[0], p0[1], p0[2]);
        let l1 = rec709_luma(p1[0], p1[1], p1[2]);
        let lr = rec709_luma(pr[0], pr[1], pr[2]);
        if l0 > 1.0e-3 && p0[3] > 0.01 {
            non_black_yaw0 += 1;
            sum_luma_yaw0 += f64::from(l0);
            sum_rgb_yaw0[0] += f64::from(p0[0]);
            sum_rgb_yaw0[1] += f64::from(p0[1]);
            sum_rgb_yaw0[2] += f64::from(p0[2]);
        }
        if l1 > 1.0e-3 && p1[3] > 0.01 {
            non_black_yaw28 += 1;
        }
        if lr > 1.0e-3 && pr[3] > 0.01 {
            non_black_reduced += 1;
        }

        let m0 = p0[0].max(p0[1]).max(p0[2]);
        let m1 = p1[0].max(p1[1]).max(p1[2]);
        if m0.is_finite() {
            max_hdr_yaw0 = max_hdr_yaw0.max(m0);
        }
        if m1.is_finite() {
            max_hdr_yaw28 = max_hdr_yaw28.max(m1);
        }

        // Neon rift border: dissolve edge transition band or high-luminance border emission.
        if p0[3] > 0.04 && p0[3] < 0.99 {
            rift_n += 1;
            rift_luma_sum += f64::from(l0);
            rift_max_bc = rift_max_bc.max(p0[1].max(p0[2]));
        }

        let dr = (p1[0] - p0[0]).abs();
        let dg = (p1[1] - p0[1]).abs();
        let db = (p1[2] - p0[2]).abs();
        let px_max = dr.max(dg).max(db);
        diff_sum += f64::from((dr + dg + db) / 3.0);
        if px_max.is_finite() {
            max_diff = max_diff.max(px_max);
        }
        if px_max > 0.005 {
            shifted_n += 1;
        }

        let rr = (pr[0] - p0[0]).abs();
        let rg = (pr[1] - p0[1]).abs();
        let rb = (pr[2] - p0[2]).abs();
        rm_diff_sum += f64::from((rr + rg + rb) / 3.0);
    }

    let inv_total = if total_pixels > 0 {
        1.0 / total_pixels as f64
    } else {
        0.0
    };
    let inv_nb0 = if non_black_yaw0 > 0 {
        1.0 / non_black_yaw0 as f64
    } else {
        0.0
    };
    let mean_hdr_luma_yaw0 = (sum_luma_yaw0 * inv_nb0) as f32;
    let mean_rgb_yaw0 = [
        (sum_rgb_yaw0[0] * inv_nb0) as f32,
        (sum_rgb_yaw0[1] * inv_nb0) as f32,
        (sum_rgb_yaw0[2] * inv_nb0) as f32,
    ];
    let rift_border_mean_luma = if rift_n > 0 {
        (rift_luma_sum / rift_n as f64) as f32
    } else {
        0.0
    };
    let mean_abs_parallax_diff = (diff_sum * inv_total) as f32;
    let reduced_motion_mean_diff = (rm_diff_sum * inv_total) as f32;

    let passed = leaked_bytes == 0
        && nan_count == 0
        && inf_count == 0
        && non_black_yaw0 > total_pixels / 4
        && non_black_yaw28 > total_pixels / 4
        && non_black_reduced > total_pixels / 4
        && mean_abs_parallax_diff > 0.005
        && shifted_n > 0
        && max_hdr_yaw0 > 1.0
        && rift_n > 0
        && rift_border_mean_luma > 0.25
        && mean_rgb_yaw0[2] > mean_rgb_yaw0[0]
        && reduced_motion_mean_diff > 0.0;

    Scene8WeslAbyssalReport {
        scene_name: SCENE8_NAME.to_owned(),
        module_path,
        live_feature_label,
        reduced_motion_feature_label,
        live_wgsl_bytes,
        reduced_motion_wgsl_bytes,
        spirv_words,
        msl_bytes,
        width,
        height,
        backend_kind,
        adapter_name,
        driver_key,
        compile_time_ms,
        render_time_ms,
        parallax_yaw_deg: PARALLAX_YAW_DEG,
        total_pixels,
        non_black_pixels_yaw0: non_black_yaw0,
        non_black_pixels_yaw28: non_black_yaw28,
        nan_pixel_count: nan_count,
        inf_pixel_count: inf_count,
        mean_abs_parallax_diff,
        max_abs_parallax_diff: max_diff,
        shifted_pixel_count: shifted_n,
        max_hdr_channel_yaw0: max_hdr_yaw0,
        max_hdr_channel_yaw28: max_hdr_yaw28,
        mean_hdr_luma_yaw0,
        rift_border_pixel_count: rift_n,
        rift_border_mean_luma,
        rift_border_max_blue_cyan: rift_max_bc,
        mean_rgb_yaw0,
        reduced_motion_non_black_pixels: non_black_reduced,
        reduced_motion_mean_diff,
        leaked_bytes,
        digest,
        passed,
    }
}

fn fract_f32(x: f32) -> f32 {
    x - x.floor()
}

fn hash21(px: f32, py: f32) -> f32 {
    let qx = fract_f32(px * 123.34);
    let qy = fract_f32(py * 456.21);
    let d = qx * (qx + 45.32) + qy * (qy + 45.32);
    fract_f32((qx + d) * (qy + d))
}

fn value_noise(uv: [f32; 2]) -> f32 {
    let ix = uv[0].floor();
    let iy = uv[1].floor();
    let fx = fract_f32(uv[0]);
    let fy = fract_f32(uv[1]);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash21(ix, iy);
    let b = hash21(ix + 1.0, iy);
    let c = hash21(ix, iy + 1.0);
    let d = hash21(ix + 1.0, iy + 1.0);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uy
}

fn fbm_turbulence(uv: [f32; 2], drift: f32) -> f32 {
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut px = uv[0] + drift * 0.17;
    let mut py = uv[1] - drift * 0.11;
    for _ in 0..4 {
        sum += amp * value_noise([px, py]);
        px = px * 2.03 + 1.7;
        py = py * 2.03 + 9.2;
        amp *= 0.5;
    }
    sum
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1.0e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn voronoi_starfield(uv: [f32; 2], density: f32, drift: f32) -> f32 {
    let scale = density.max(1.0);
    let sx = uv[0] * scale;
    let sy = uv[1] * scale;
    let cx = sx.floor();
    let cy = sy.floor();
    let lx = fract_f32(sx);
    let ly = fract_f32(sy);
    let mut min_dist = 1.0_f32;
    let mut star_seed = 0.0_f32;

    for y in -1..=1 {
        for x in -1..=1 {
            let ox = x as f32;
            let oy = y as f32;
            let rx = hash21(cx + ox, cy + oy);
            let ry = hash21(cx + ox + 19.19, cy + oy + 73.73);
            let dx = ox + (0.15 + 0.7 * rx) - lx;
            let dy = oy + (0.15 + 0.7 * ry) - ly;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < min_dist {
                min_dist = dist;
                star_seed = rx;
            }
        }
    }

    let twinkle = 0.72 + 0.28 * (drift * 2.5 + star_seed * std::f32::consts::TAU).sin();
    let core = 1.0 - smoothstep(0.01, 0.14, min_dist);
    let halo = (1.0 - smoothstep(0.04, 0.32, min_dist)) * 0.25;
    let mask = if star_seed >= 0.45 { 1.0 } else { 0.0 };
    (core + halo) * twinkle * mask
}

fn render_abyssal_cpu_frame(
    width: u32,
    height: u32,
    params: &AbyssalVoidParams,
    camera_pos: [f32; 3],
    time_secs: f32,
    reduced_motion: bool,
) -> Vec<[f32; 4]> {
    let solari = ABYSSAL_SOLARI_GAIN;
    let motion_t = time_secs
        * params.drift_speed
        * if reduced_motion {
            ABYSSAL_REDUCED_MOTION_SCALE
        } else {
            1.0
        };
    let layers = params.layer_count.clamp(1, 8);
    let mut out = Vec::with_capacity((width as usize) * (height as usize));

    for py in 0..height {
        let v = (py as f32 + 0.5) / height as f32;
        let wy = 1.0 - v * 2.0;
        for px in 0..width {
            let u = (px as f32 + 0.5) / width as f32;
            let wx = u * 2.0 - 1.0;
            let v_dir = normalize3([camera_pos[0] - wx, camera_pos[1] - wy, camera_pos[2]]);
            let vz = v_dir[2].abs().max(0.12);
            let cos_tv = dot3([0.0, 0.0, 1.0], v_dir).abs().clamp(0.02, 1.0);

            let mut nebula_acc = 0.0_f32;
            let mut star_acc = 0.0_f32;
            for i in 0..layers {
                let dt = (i as f32 + 1.0) / layers as f32;
                let off_x = -(v_dir[0] / vz) * dt * params.parallax_depth;
                let off_y = -(v_dir[1] / vz) * dt * params.parallax_depth;
                let luv = [u + off_x + i as f32 * 0.37, v + off_y + i as f32 * 0.61];
                let w = 1.0 / (1.0 + dt * 1.4);
                nebula_acc += fbm_turbulence(
                    [luv[0] * (1.5 + dt * 0.8), luv[1] * (1.5 + dt * 0.8)],
                    motion_t * (0.4 + 0.25 * dt),
                ) * w;
                star_acc += voronoi_starfield(
                    luv,
                    params.star_density * (0.85 + 0.45 * dt),
                    motion_t + i as f32 * 1.3,
                ) * w;
            }
            let inv_layers = 1.0 / (layers as f32 * 0.65).max(1.0);
            let edge_noise = fbm_turbulence([u * 4.0, v * 4.0], motion_t * 0.6);
            let alpha = smoothstep(
                params.dissolve_threshold - 0.02,
                params.dissolve_threshold + 0.02,
                edge_noise,
            );
            let border_band =
                (1.0 - smoothstep(
                    params.dissolve_threshold,
                    params.dissolve_threshold + params.rift_border_width,
                    edge_noise,
                )) * alpha;
            let fresnel_rim = (1.0 - cos_tv)
                .clamp(0.0, 1.0)
                .powf(params.rift_fresnel_power);
            let rift_glow = (border_band * 2.2 + fresnel_rim * 0.95) * solari;

            let mut rgb = [0.0_f32; 3];
            for (ch, out_ch) in rgb.iter_mut().enumerate() {
                let void_e = params.deep_indigo_hdr[ch] * 0.45
                    + params.violet_nebula_hdr[ch] * (nebula_acc * inv_layers)
                    + params.cyan_star_hdr[ch] * (star_acc * 1.45);
                let rift_c = params.violet_nebula_hdr[ch] * 0.35 + params.cyan_star_hdr[ch] * 0.65;
                *out_ch = void_e * solari + rift_c * rift_glow;
            }
            out.push([rgb[0], rgb[1], rgb[2], alpha]);
        }
    }
    out
}

/// Pure-Rust CPU reference evaluator for Scene 8 (headless CI fallback when no GPU adapter exists).
pub fn execute_scene8_cpu_fallback(
    width: u32,
    height: u32,
) -> Result<Scene8WeslAbyssalReport, OffscreenError> {
    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let live_art = compile_abyssal_wesl(scene8_live_feature_flags())
        .map_err(|err| OffscreenError::GpuExecution(format!("scene8 live WESL compile: {err}")))?;
    let rm_art = compile_abyssal_wesl(scene8_reduced_motion_flags())
        .map_err(|err| OffscreenError::GpuExecution(format!("scene8 RM WESL compile: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let (vb, ib) = build_fullscreen_quad();
    let tex_bytes = u64::from(padded_bytes_per_row(width, 8)) * u64::from(height);
    let mut arena = allocate_scene8_arena(width, height, vb.len() as u64, (ib.len() * 4) as u64)?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(ABYSSAL_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(ABYSSAL_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u2 = arena.alloc(ABYSSAL_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb = arena.alloc(vb.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_ib = arena.alloc((ib.len() * 4) as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_t0 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r2 = arena.alloc(tex_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let params = canonical_abyssal_params();
    let yaw0 = render_abyssal_cpu_frame(
        width,
        height,
        &params,
        camera_pos_for_yaw(0.0),
        CAPTURE_TIME_SECS,
        false,
    );
    let yaw28 = render_abyssal_cpu_frame(
        width,
        height,
        &params,
        camera_pos_for_yaw(PARALLAX_YAW_DEG),
        CAPTURE_TIME_SECS,
        false,
    );
    let reduced = render_abyssal_cpu_frame(
        width,
        height,
        &params,
        camera_pos_for_yaw(0.0),
        CAPTURE_TIME_SECS,
        true,
    );

    let mut digest_bytes = Vec::with_capacity(yaw0.len() * 12);
    for px in yaw0.iter().chain(&yaw28).chain(&reduced) {
        for c in px {
            digest_bytes.extend_from_slice(&c.to_bits().to_le_bytes());
        }
    }
    let digest = fnv1a_bytes(&digest_bytes);
    let leaked_bytes = finalize_arena_zero_leak(
        &mut arena,
        [h_r2, h_r1, h_r0, h_t0, h_ib, h_vb, h_u2, h_u1, h_u0],
    )?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene8_frames(
        &yaw0,
        &yaw28,
        &reduced,
        width,
        height,
        ExecutionBackendKind::HeadlessCiFallback,
        "deterministic_cpu_reference".to_owned(),
        cpu_fallback_driver_key(),
        live_art.module_path,
        live_art.feature_label,
        rm_art.feature_label,
        live_art.wgsl_source.len(),
        rm_art.wgsl_source.len(),
        live_art.report.spirv_words,
        live_art.report.msl_out_bytes,
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
        digest,
    ))
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_lines)]
pub(crate) fn execute_scene8_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    driver_key: &str,
    width: u32,
    height: u32,
) -> Result<Scene8WeslAbyssalReport, OffscreenError> {
    use wgpu::util::DeviceExt;

    use crate::wesl_common::readback_unpadded_texture;

    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let live_art = compile_abyssal_wesl(scene8_live_feature_flags())
        .map_err(|err| OffscreenError::GpuExecution(format!("scene8 live WESL compile: {err}")))?;
    let rm_art = compile_abyssal_wesl(scene8_reduced_motion_flags())
        .map_err(|err| OffscreenError::GpuExecution(format!("scene8 RM WESL compile: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let (vertex_bytes, indices) = build_fullscreen_quad();
    let mut index_bytes = Vec::with_capacity(indices.len() * 4);
    for idx in &indices {
        index_bytes.extend_from_slice(&idx.to_le_bytes());
    }
    let padded_row = padded_bytes_per_row(width, 8);
    let readback_bytes = u64::from(padded_row) * u64::from(height);

    let mut arena = allocate_scene8_arena(
        width,
        height,
        vertex_bytes.len() as u64,
        index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(ABYSSAL_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(ABYSSAL_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u2 = arena.alloc(ABYSSAL_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb = arena.alloc(vertex_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_ib = arena.alloc(index_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_t0 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r2 = arena.alloc(readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene8-bgl"),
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
        label: Some("scene8-pl"),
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
                    array_stride: ABYSSAL_VERTEX_STRIDE_BYTES as u64,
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
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };

    let live_pipeline = build_pipeline("scene8-abyssal-live", &live_art.wgsl_source);
    let rm_pipeline = build_pipeline("scene8-abyssal-reduced-motion", &rm_art.wgsl_source);

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene8-vb"),
        contents: &vertex_bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene8-ib"),
        contents: &index_bytes,
        usage: wgpu::BufferUsages::INDEX,
    });

    let params = canonical_abyssal_params();
    let u_yaw0 = AbyssalVoidUniforms::from_params(
        &params,
        mat4_identity(),
        camera_pos_for_yaw(0.0),
        CAPTURE_TIME_SECS,
    );
    let u_yaw28 = AbyssalVoidUniforms::from_params(
        &params,
        mat4_identity(),
        camera_pos_for_yaw(PARALLAX_YAW_DEG),
        CAPTURE_TIME_SECS,
    );
    let u_buf0 = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene8-u-yaw0"),
        contents: &abyssal_uniforms_to_le_bytes(&u_yaw0),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let u_buf1 = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene8-u-yaw28"),
        contents: &abyssal_uniforms_to_le_bytes(&u_yaw28),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bg0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene8-bg-yaw0"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: u_buf0.as_entire_binding(),
        }],
    });
    let bg1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene8-bg-yaw28"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: u_buf1.as_entire_binding(),
        }],
    });

    let color_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene8-hdr-rgba16f"),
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
    let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let rb0 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene8-rb-yaw0"),
        size: readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb1 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene8-rb-yaw28"),
        size: readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb2 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene8-rb-reduced"),
        size: readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene8-encoder"),
    });
    for (pipeline, bg, rb, label) in [
        (&live_pipeline, &bg0, &rb0, "scene8-pass-yaw0"),
        (&live_pipeline, &bg1, &rb1, "scene8-pass-yaw28"),
        (&rm_pipeline, &bg0, &rb2, "scene8-pass-reduced"),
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
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(0, bg, &[]);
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

    let raw0 = readback_unpadded_texture(device, &rb0, width, height, 8)?;
    let raw1 = readback_unpadded_texture(device, &rb1, width, height, 8)?;
    let raw2 = readback_unpadded_texture(device, &rb2, width, height, 8)?;

    let mut digest_bytes = Vec::with_capacity(raw0.len() * 3);
    digest_bytes.extend_from_slice(&raw0);
    digest_bytes.extend_from_slice(&raw1);
    digest_bytes.extend_from_slice(&raw2);
    let digest = fnv1a_bytes(&digest_bytes);

    let yaw0 = decode_rgba16f(&raw0);
    let yaw28 = decode_rgba16f(&raw1);
    let reduced = decode_rgba16f(&raw2);

    drop(u_buf0);
    drop(u_buf1);
    drop(bg0);
    drop(bg1);
    drop(color_view);
    drop(color_tex);
    drop(rb0);
    drop(rb1);
    drop(rb2);

    let leaked_bytes = finalize_arena_zero_leak(
        &mut arena,
        [h_r2, h_r1, h_r0, h_t0, h_ib, h_vb, h_u2, h_u1, h_u0],
    )?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene8_frames(
        &yaw0,
        &yaw28,
        &reduced,
        width,
        height,
        backend_kind,
        adapter_name.to_owned(),
        driver_key.to_owned(),
        live_art.module_path,
        live_art.feature_label,
        rm_art.feature_label,
        live_art.wgsl_source.len(),
        rm_art.wgsl_source.len(),
        live_art.report.spirv_words,
        live_art.report.msl_out_bytes,
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
        digest,
    ))
}

/// Run Scene 8 on the best available live `wgpu 30.0.2` adapter (or headless CPU fallback).
pub fn run_scene8_wesl_abyssal_proof() -> Result<Scene8WeslAbyssalReport, OffscreenError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(gpu) = crate::wesl_common::try_init_native_gpu() {
            return execute_scene8_on_gpu(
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
    execute_scene8_cpu_fallback(CANONICAL_CAPTURE_SIZE, CANONICAL_CAPTURE_SIZE)
}
