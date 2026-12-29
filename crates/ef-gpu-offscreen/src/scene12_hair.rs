//! Scene 12: Live `wgpu 30.0.2` WESL Marschner/Kajiya-Kay hair shader proof (`512x512`).
//!
//! Compiles `bevy_wesl_hair::WESL_HAIR_MARSCHNER_CARDS` (`hair_marschner_cards.wesl`) across
//! three distinct permutations through `ef_shader_lab::wesl_pipeline` and `naga 30.0.2`:
//! 1. `angel_ring_full` (`Rgba16Float` HDR, volumetric strands + anime angel-ring band)
//! 2. `desktop_cards_hdr` (`Rgba16Float` HDR, flow-map hair cards, no angel ring)
//! 3. `webgl2_cards_ldr` (`Rgba8Unorm` LDR, hue-preserving soft-shoulder clamp under hot key light)
//!
//! Renders a `512x512` procedural hair dome and verifies:
//! - Upper-crown luminance rises measurably in `angel_ring_full` vs `desktop_cards_hdr`.
//! - Zero `NaN` or `Inf` pixels and non-trivial shifted pixel percentage across HDR passes.
//! - `webgl2_cards_ldr` keeps peak channel `<= 1.0 + 1e-4` (and soft-shoulder `< 0.995`)
//!   even under an elevated hot key light.
//! - Zero leaked GPU arena bytes via `ef-gpu-arena-verifier`.

use std::f32::consts::TAU;
use std::time::Instant;

use bevy_wesl_hair::{
    HAIR_UNIFORM_BYTES, HairMaterialUniforms, HairPermutation, HairPreset, HairShadeFrame,
    apply_hair_tone_clamp, compile_hair_wesl, evaluate_angel_ring, evaluate_marschner_lobes,
};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use serde::{Deserialize, Serialize};

use crate::harness::{
    CANONICAL_CAPTURE_SIZE, ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES,
    validate_dimensions,
};
use crate::scene9_gemstone::decode_rgba16f;
use crate::wesl_common::{
    cpu_fallback_driver_key, dot3, finalize_arena_zero_leak, fnv1a_bytes, mat4_look_at_rh,
    mat4_mul, mat4_perspective_rh_zo, normalize3, padded_bytes_per_row, rec709_luma,
};

/// Canonical Scene 12 identifier.
pub const SCENE12_NAME: &str = "any_hair_marschner";

/// Byte stride of each hair dome vertex:
/// `position[3] + normal[3] + tangent[3] + uv[2] + flow_and_strand_id[4]` = 60 bytes.
pub const HAIR_VERTEX_STRIDE_BYTES: usize = 60;

/// Hair dome tessellation resolution.
const DOME_RINGS: u32 = 48;
const DOME_COLS: u32 = 64;
const DOME_RADIUS: f32 = 0.85;
const DOME_Y_SCALE: f32 = 1.05;
const DOME_THETA_MIN: f32 = 0.10;
const DOME_THETA_MAX: f32 = 1.95;

/// Camera and lighting tuned so the angel-ring highlight band lands squarely on the upper crown.
const SCENE12_CAMERA_POS: [f32; 3] = [0.0, 0.88, 2.20];
const SCENE12_CAMERA_TARGET: [f32; 3] = [0.0, 0.08, 0.0];
const SCENE12_FOVY_DEG: f32 = 44.0;
const SCENE12_KEY_LIGHT_DIR: [f32; 3] = [0.18, 0.94, 0.29];
const SCENE12_HDR_LIGHT_INTENSITY: f32 = 2.40;
/// Hot key light used exclusively on the `webgl2_cards_ldr` pass to exercise the soft shoulder.
const SCENE12_LDR_HOT_LIGHT_INTENSITY: f32 = 8.50;
const SCENE12_LDR_HOT_EXPOSURE: f32 = 1.50;

/// Maximum permitted channel value in `webgl2_cards_ldr` readback.
pub const SCENE12_LDR_MAX_CHANNEL_LIMIT: f32 = 1.0 + 1.0e-4;

/// Per-permutation compilation metadata from `ef_shader_lab::wesl_pipeline` + `naga 30.0.2`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HairPermutationMetrics {
    /// Permutation identifier (`angel_ring_full`, `desktop_cards_hdr`, `webgl2_cards_ldr`).
    pub permutation_label: String,
    /// Emitted pure WGSL byte length.
    pub wgsl_bytes: usize,
    /// Validated `naga` SPIR-V output word count.
    pub spirv_words: usize,
    /// Validated `naga` MSL output byte length.
    pub msl_bytes: usize,
}

/// Verified Scene 12 Marschner/Kajiya-Kay hair shader audit report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene12HairMarschnerReport {
    /// Logical scene identifier (`any_hair_marschner`).
    pub scene_name: String,
    /// WESL module path (`package::hair_marschner_cards`).
    pub module_path: String,
    /// Clean-room hair preset key used for rendering (`indigo_violet`).
    pub preset_key: String,
    /// Per-permutation `naga 30.0.2` size metrics in execution order.
    pub permutations: Vec<HairPermutationMetrics>,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Hair dome vertex count.
    pub vertex_count: u32,
    /// Hair dome triangle index count.
    pub index_count: u32,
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
    /// Non-black pixels rendered in `angel_ring_full`.
    pub angel_ring_non_black_pixels: u64,
    /// Non-black pixels rendered in `desktop_cards_hdr`.
    pub desktop_cards_non_black_pixels: u64,
    /// Non-black pixels rendered in `webgl2_cards_ldr`.
    pub webgl2_ldr_non_black_pixels: u64,
    /// NaN pixel count across all three passes (must be `0`).
    pub nan_pixel_count: u64,
    /// Inf pixel count across all three passes (must be `0`).
    pub inf_pixel_count: u64,
    /// Mean Rec.709 HDR luminance across the upper-crown region in `angel_ring_full`.
    pub upper_crown_luma_angel_ring: f32,
    /// Mean Rec.709 HDR luminance across the upper-crown region in `desktop_cards_hdr`.
    pub upper_crown_luma_desktop_cards: f32,
    /// Upper-crown luminance lift (`angel_ring_full - desktop_cards_hdr`, must be `> 0.02`).
    pub upper_crown_luma_lift: f32,
    /// Pixel count inside the upper-crown audit region.
    pub upper_crown_pixel_count: u64,
    /// Peak HDR RGB channel in `angel_ring_full`.
    pub angel_ring_peak_hdr: f32,
    /// Peak HDR RGB channel in `desktop_cards_hdr`.
    pub desktop_cards_peak_hdr: f32,
    /// Mean absolute RGB difference between `angel_ring_full` and `desktop_cards_hdr`.
    pub hdr_mean_abs_diff: f32,
    /// Maximum single-channel absolute difference between HDR passes.
    pub hdr_max_abs_diff: f32,
    /// Pixels differing by `> 0.005` in any RGB channel between HDR passes.
    pub hdr_shifted_pixel_count: u64,
    /// Percentage of total pixels differing by `> 0.005` between HDR passes.
    pub hdr_shifted_pct: f32,
    /// Peak RGB channel observed in `webgl2_cards_ldr` under hot key light (`<= 1.0 + 1e-4`).
    pub webgl2_ldr_max_channel: f32,
    /// Mean Rec.709 luminance of rendered pixels in `webgl2_cards_ldr`.
    pub webgl2_ldr_mean_luma: f32,
    /// Count of `webgl2_cards_ldr` pixels hitting raw `255` on any RGB channel.
    pub webgl2_ldr_saturated_255_pixels: u64,
    /// Hot key light intensity applied to `webgl2_cards_ldr`.
    pub webgl2_ldr_hot_light_intensity: f32,
    /// Live GPU arena bytes remaining after free + `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest spanning all three readbacks.
    pub digest: u64,
    /// `true` when all finiteness, crown-ring lift, LDR clamp, and zero-leak checks passed.
    pub passed: bool,
}

/// Procedural cranial hair dome mesh matching `hair_marschner_cards.wesl` vertex inputs.
struct HairDomeGeometry {
    vertex_bytes: Vec<u8>,
    index_bytes: Vec<u8>,
    vertex_count: u32,
    index_count: u32,
}

fn build_hair_dome_geometry() -> HairDomeGeometry {
    let ring_stride = DOME_COLS + 1;
    let vertex_count = (DOME_RINGS + 1) * ring_stride;
    let index_count = DOME_RINGS * DOME_COLS * 6;
    let mut vertex_bytes = Vec::with_capacity((vertex_count as usize) * HAIR_VERTEX_STRIDE_BYTES);
    let mut index_bytes = Vec::with_capacity((index_count as usize) * 4);

    for ring in 0..=DOME_RINGS {
        let root_to_tip = (ring as f32) / (DOME_RINGS as f32);
        let theta = DOME_THETA_MIN + root_to_tip * (DOME_THETA_MAX - DOME_THETA_MIN);
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        for col in 0..=DOME_COLS {
            let u = (col as f32) / (DOME_COLS as f32);
            let phi = (u - 0.5) * TAU;
            let sin_p = phi.sin();
            let cos_p = phi.cos();

            let px = DOME_RADIUS * sin_t * sin_p;
            let py = DOME_RADIUS * cos_t * DOME_Y_SCALE;
            let pz = DOME_RADIUS * sin_t * cos_p;
            let normal = normalize3([sin_t * sin_p, cos_t / DOME_Y_SCALE, sin_t * cos_p]);
            let tangent = normalize3([cos_t * sin_p, -sin_t * DOME_Y_SCALE, cos_t * cos_p]);
            let flow_u = 0.5 + 0.08 * (phi * 6.0 + root_to_tip * 4.0).sin();
            let flow_v = 0.5 + 0.04 * (phi * 4.0).cos();
            let strand_id = (col % DOME_COLS) as f32;

            for f in [
                px,
                py,
                pz,
                normal[0],
                normal[1],
                normal[2],
                tangent[0],
                tangent[1],
                tangent[2],
                u,
                root_to_tip,
                flow_u,
                flow_v,
                strand_id,
                root_to_tip,
            ] {
                vertex_bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
    }

    for ring in 0..DOME_RINGS {
        for col in 0..DOME_COLS {
            let i00 = ring * ring_stride + col;
            let i10 = (ring + 1) * ring_stride + col;
            let i11 = (ring + 1) * ring_stride + col + 1;
            let i01 = ring * ring_stride + col + 1;
            // Outward CCW winding matching front-facing dome normals.
            for idx in [i00, i10, i11, i00, i11, i01] {
                index_bytes.extend_from_slice(&idx.to_le_bytes());
            }
        }
    }

    HairDomeGeometry {
        vertex_bytes,
        index_bytes,
        vertex_count,
        index_count,
    }
}

fn hair_view_proj(width: u32, height: u32) -> [[f32; 4]; 4] {
    let aspect = (width as f32) / (height.max(1) as f32);
    let proj = mat4_perspective_rh_zo(SCENE12_FOVY_DEG.to_radians(), aspect, 0.1, 20.0);
    let view = mat4_look_at_rh(SCENE12_CAMERA_POS, SCENE12_CAMERA_TARGET, [0.0, 1.0, 0.0]);
    mat4_mul(proj, view)
}

fn encode_hair_uniforms_le(u: &HairMaterialUniforms) -> [u8; HAIR_UNIFORM_BYTES] {
    let mut out = [0_u8; HAIR_UNIFORM_BYTES];
    let mut offset = 0_usize;
    for col in &u.view_proj {
        for &v in col {
            out[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
            offset += 4;
        }
    }
    for vec in [
        u.camera_pos_alpha_cutoff,
        u.light_dir_intensity,
        u.root_color_melanin,
        u.tip_color_pheomelanin,
        u.tint_color_scatter,
        u.lobe_r_params,
        u.lobe_trt_params,
        u.angel_ring_params,
        u.flow_strand_params,
        u.tone_and_misc,
    ] {
        for v in vec {
            out[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
            offset += 4;
        }
    }
    debug_assert_eq!(offset, HAIR_UNIFORM_BYTES);
    out
}

fn build_hair_uniforms(
    preset: HairPreset,
    width: u32,
    height: u32,
    light_intensity: f32,
    hdr_exposure: f32,
) -> Result<HairMaterialUniforms, OffscreenError> {
    let mut cfg = preset.config();
    cfg.alpha_cutoff = 0.15;
    cfg.hdr_exposure = hdr_exposure;
    cfg.validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene12 hair config: {err}")))?;
    Ok(HairMaterialUniforms::from_config(
        &cfg,
        hair_view_proj(width, height),
        SCENE12_CAMERA_POS,
        SCENE12_KEY_LIGHT_DIR,
        light_intensity,
    ))
}

fn decode_rgba8_unorm(raw: &[u8]) -> (Vec<[f32; 4]>, u64) {
    let mut out = Vec::with_capacity(raw.len() / 4);
    let mut sat_255 = 0_u64;
    for px in raw.as_chunks::<4>().0 {
        if px[0] == 255 || px[1] == 255 || px[2] == 255 {
            sat_255 += 1;
        }
        out.push([
            f32::from(px[0]) / 255.0,
            f32::from(px[1]) / 255.0,
            f32::from(px[2]) / 255.0,
            f32::from(px[3]) / 255.0,
        ]);
    }
    (out, sat_255)
}

fn allocate_hair_arena(
    width: u32,
    height: u32,
    vb_bytes: u64,
    ib_bytes: u64,
) -> Result<GpuArenaAllocator, OffscreenError> {
    let align = STAGING_ALIGNMENT_BYTES;
    let u_slot = align_up_checked(HAIR_UNIFORM_BYTES as u64, align)
        .ok_or_else(|| OffscreenError::GpuExecution("hair uniform alignment overflow".into()))?;
    let hdr_bytes = u64::from(padded_bytes_per_row(width, 8)) * u64::from(height);
    let ldr_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);
    let depth_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);
    let total = u_slot * 3
        + align_up_checked(vb_bytes, align).unwrap_or(vb_bytes)
        + align_up_checked(ib_bytes, align).unwrap_or(ib_bytes)
        + align_up_checked(hdr_bytes, align).unwrap_or(hdr_bytes) * 3
        + align_up_checked(ldr_bytes, align).unwrap_or(ldr_bytes) * 2
        + align_up_checked(depth_bytes, align).unwrap_or(depth_bytes);
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        16,
    )?)
}

fn is_finite_rgba(p: [f32; 4]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite() && p[3].is_finite()
}

#[allow(clippy::too_many_arguments)]
fn audit_scene12_frames(
    angel_ring: &[[f32; 4]],
    desktop_cards: &[[f32; 4]],
    webgl2_ldr: &[[f32; 4]],
    ldr_saturated_255_pixels: u64,
    width: u32,
    height: u32,
    vertex_count: u32,
    index_count: u32,
    module_path: String,
    preset_key: String,
    permutations: Vec<HairPermutationMetrics>,
    backend_kind: ExecutionBackendKind,
    adapter_name: String,
    driver_key: String,
    compile_time_ms: f64,
    render_time_ms: f64,
    leaked_bytes: u64,
    digest: u64,
) -> Scene12HairMarschnerReport {
    let total_pixels = u64::from(width) * u64::from(height);
    let mut nan_count = 0_u64;
    let mut inf_count = 0_u64;
    let mut ar_nb = 0_u64;
    let mut dc_nb = 0_u64;
    let mut ldr_nb = 0_u64;
    let mut ar_peak = 0.0_f32;
    let mut dc_peak = 0.0_f32;
    let mut ldr_max_ch = 0.0_f32;
    let mut ldr_luma_sum = 0.0_f64;

    let mut diff_sum = 0.0_f64;
    let mut max_diff = 0.0_f32;
    let mut shifted_count = 0_u64;

    // Upper-crown region captures the top-half dome arc where the anime angel-ring band sits.
    let crown_y_min = height / 10;
    let crown_y_max = (height * 55) / 100;
    let crown_x_min = width / 5;
    let crown_x_max = (width * 4) / 5;
    let mut crown_ar_sum = 0.0_f64;
    let mut crown_dc_sum = 0.0_f64;
    let mut crown_count = 0_u64;

    for y in 0..height {
        let in_crown_y = y >= crown_y_min && y < crown_y_max;
        for x in 0..width {
            let idx = (y * width + x) as usize;
            let pa = angel_ring[idx];
            let pd = desktop_cards[idx];
            let pl = webgl2_ldr[idx];

            let ok_all = is_finite_rgba(pa) && is_finite_rgba(pd) && is_finite_rgba(pl);
            if !ok_all {
                for c in pa.iter().chain(&pd).chain(&pl) {
                    if c.is_nan() {
                        nan_count += 1;
                    } else if c.is_infinite() {
                        inf_count += 1;
                    }
                }
                continue;
            }

            let ma = pa[0].max(pa[1]).max(pa[2]);
            let md = pd[0].max(pd[1]).max(pd[2]);
            let ml = pl[0].max(pl[1]).max(pl[2]);
            ar_peak = ar_peak.max(ma);
            dc_peak = dc_peak.max(md);
            ldr_max_ch = ldr_max_ch.max(ml);

            if ma > 0.005 {
                ar_nb += 1;
            }
            if md > 0.005 {
                dc_nb += 1;
            }
            if ml > 0.005 {
                ldr_nb += 1;
                ldr_luma_sum += f64::from(rec709_luma(pl[0], pl[1], pl[2]));
            }

            let dr = (pa[0] - pd[0]).abs();
            let dg = (pa[1] - pd[1]).abs();
            let db = (pa[2] - pd[2]).abs();
            let px_max = dr.max(dg).max(db);
            diff_sum += f64::from((dr + dg + db) / 3.0);
            if px_max > max_diff {
                max_diff = px_max;
            }
            if px_max > 0.005 {
                shifted_count += 1;
            }

            if in_crown_y && x >= crown_x_min && x < crown_x_max && (ma > 0.005 || md > 0.005) {
                crown_ar_sum += f64::from(rec709_luma(pa[0], pa[1], pa[2]));
                crown_dc_sum += f64::from(rec709_luma(pd[0], pd[1], pd[2]));
                crown_count += 1;
            }
        }
    }

    let upper_crown_luma_angel_ring = (crown_ar_sum / (crown_count.max(1) as f64)) as f32;
    let upper_crown_luma_desktop_cards = (crown_dc_sum / (crown_count.max(1) as f64)) as f32;
    let upper_crown_luma_lift = upper_crown_luma_angel_ring - upper_crown_luma_desktop_cards;
    let hdr_mean_abs_diff = (diff_sum / (total_pixels.max(1) as f64)) as f32;
    let hdr_shifted_pct = (shifted_count as f32) * 100.0 / (total_pixels.max(1) as f32);
    let webgl2_ldr_mean_luma = (ldr_luma_sum / (ldr_nb.max(1) as f64)) as f32;

    let min_coverage = (total_pixels / 10).max(1);
    let passed = leaked_bytes == 0
        && nan_count == 0
        && inf_count == 0
        && ar_nb >= min_coverage
        && dc_nb >= min_coverage
        && ldr_nb >= min_coverage
        && crown_count > 0
        && upper_crown_luma_lift > 0.02
        && hdr_shifted_pct > 2.0
        && ldr_max_ch <= SCENE12_LDR_MAX_CHANNEL_LIMIT
        && ldr_max_ch < 0.995
        && ldr_saturated_255_pixels == 0
        && webgl2_ldr_mean_luma > 0.05;

    Scene12HairMarschnerReport {
        scene_name: SCENE12_NAME.to_owned(),
        module_path,
        preset_key,
        permutations,
        width,
        height,
        vertex_count,
        index_count,
        backend_kind,
        adapter_name,
        driver_key,
        compile_time_ms,
        render_time_ms,
        total_pixels,
        angel_ring_non_black_pixels: ar_nb,
        desktop_cards_non_black_pixels: dc_nb,
        webgl2_ldr_non_black_pixels: ldr_nb,
        nan_pixel_count: nan_count,
        inf_pixel_count: inf_count,
        upper_crown_luma_angel_ring,
        upper_crown_luma_desktop_cards,
        upper_crown_luma_lift,
        upper_crown_pixel_count: crown_count,
        angel_ring_peak_hdr: ar_peak,
        desktop_cards_peak_hdr: dc_peak,
        hdr_mean_abs_diff,
        hdr_max_abs_diff: max_diff,
        hdr_shifted_pixel_count: shifted_count,
        hdr_shifted_pct,
        webgl2_ldr_max_channel: ldr_max_ch,
        webgl2_ldr_mean_luma,
        webgl2_ldr_saturated_255_pixels: ldr_saturated_255_pixels,
        webgl2_ldr_hot_light_intensity: SCENE12_LDR_HOT_LIGHT_INTENSITY,
        leaked_bytes,
        digest,
        passed,
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1.0e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn render_hair_cpu_frame(
    width: u32,
    height: u32,
    preset: HairPreset,
    angel_ring_enabled: bool,
    ldr_enabled: bool,
    light_intensity: f32,
    hdr_exposure: f32,
) -> Vec<[f32; 4]> {
    let mut cfg = preset.config();
    cfg.alpha_cutoff = 0.15;
    cfg.hdr_exposure = hdr_exposure;
    let l_dir = normalize3(SCENE12_KEY_LIGHT_DIR);
    let mut out = Vec::with_capacity((width as usize) * (height as usize));

    for y in 0..height {
        let ny = 1.0 - 2.0 * ((y as f32 + 0.5) / (height as f32));
        for x in 0..width {
            let nx = 2.0 * ((x as f32 + 0.5) / (width as f32)) - 1.0;
            let sx = nx * 1.15;
            let sy = ny * 1.15;
            let r2 = sx * sx + sy * sy;
            if r2 > 0.72 {
                out.push([0.0, 0.0, 0.0, 0.0]);
                continue;
            }
            let sz = (0.72 - r2).max(0.0).sqrt();
            let pos = [sx, sy, sz];
            let normal = normalize3([sx, sy / DOME_Y_SCALE, sz]);
            let theta = normal[1].clamp(-1.0, 1.0).acos();
            let phi = normal[0].atan2(normal[2]);
            let root_to_tip =
                ((theta - DOME_THETA_MIN) / (DOME_THETA_MAX - DOME_THETA_MIN)).clamp(0.0, 1.0);
            let tangent = normalize3([
                theta.cos() * phi.sin(),
                -theta.sin() * DOME_Y_SCALE,
                theta.cos() * phi.cos(),
            ]);
            let view_dir = normalize3([
                SCENE12_CAMERA_POS[0] - pos[0],
                SCENE12_CAMERA_POS[1] - pos[1],
                SCENE12_CAMERA_POS[2] - pos[2],
            ]);
            let comb = 0.5 + 0.5 * ((phi / TAU + 0.5) * 48.0 * TAU).sin();
            let jitter = (comb - 0.5) * 0.08;
            let depth_ao = (1.0 - cfg.strand_depth_ao
                + cfg.strand_depth_ao * (0.50 + 0.50 * root_to_tip))
                .clamp(0.18, 1.0);

            let frame = HairShadeFrame {
                tangent,
                normal,
                light_dir: l_dir,
                view_dir,
            };
            let lobes = evaluate_marschner_lobes(&frame, &cfg, jitter);
            let ring = evaluate_angel_ring(&frame, root_to_tip, &cfg, jitter, angel_ring_enabled);

            let base_albedo = mix3(
                cfg.root_color,
                cfg.tip_color,
                smoothstep(0.08, 0.92, root_to_tip),
            );
            let n_dot_l = dot3(normal, l_dir);
            let wrap_diffuse = ((n_dot_l + 0.55) / 1.55).clamp(0.0, 1.0);
            let n_dot_v = dot3(normal, view_dir).abs().clamp(0.05, 1.0);
            let fresnel = 0.046 + (1.0 - 0.046) * (1.0 - n_dot_v).powf(5.0);
            let scatter_tint = mix3(
                base_albedo,
                [
                    base_albedo[0] * cfg.tint_color[0],
                    base_albedo[1] * cfg.tint_color[1],
                    base_albedo[2] * cfg.tint_color[2],
                ],
                0.55 + 0.35 * cfg.pheomelanin,
            );
            let absorb_scale = 1.0 + (0.42 - 1.0) * (cfg.melanin * 0.65);

            let mut hdr = [0.0_f32; 3];
            let ring_mix = mix3([1.0, 1.0, 1.0], cfg.tint_color, 0.25);
            let trt_mix = mix3(scatter_tint, cfg.tint_color, 0.45);
            let rim_mix = mix3(base_albedo, [1.0, 1.0, 1.0], 0.35);
            for c in 0..3 {
                let diffuse = base_albedo[c] * (wrap_diffuse * 0.85 + cfg.ambient_fill) * depth_ao;
                let r_rgb = lobes.lobe_r * (0.75 + 0.55 * fresnel);
                let tt_rgb = scatter_tint[c] * lobes.lobe_tt * absorb_scale;
                let trt_rgb = trt_mix[c] * lobes.lobe_trt * (0.65 + 0.35 * cfg.scatter_weight);
                let ring_rgb = ring_mix[c] * ring;
                let rim_rgb = rim_mix[c] * fresnel * cfg.grazing_rim_boost * depth_ao;
                hdr[c] =
                    (diffuse + (r_rgb + tt_rgb + trt_rgb + ring_rgb) * light_intensity + rim_rgb)
                        * hdr_exposure;
            }
            let clamped = apply_hair_tone_clamp(hdr, cfg.ldr_shoulder, ldr_enabled);
            out.push([clamped[0], clamped[1], clamped[2], 1.0]);
        }
    }
    out
}

/// Pure-Rust deterministic CPU fallback for Scene 12 (headless CI without a GPU adapter).
pub fn execute_scene12_cpu_fallback(
    width: u32,
    height: u32,
) -> Result<Scene12HairMarschnerReport, OffscreenError> {
    let _ = validate_dimensions(width, height)?;
    let target_perms = [
        HairPermutation::AngelRingFull,
        HairPermutation::DesktopCardsHdr,
        HairPermutation::Webgl2CardsLdr,
    ];
    let compile_start = Instant::now();
    let mut permutations = Vec::with_capacity(target_perms.len());
    let mut module_path = String::new();
    for perm in target_perms {
        let compiled = compile_hair_wesl(perm)
            .map_err(|err| OffscreenError::GpuExecution(format!("scene12 WESL compile: {err}")))?;
        if module_path.is_empty() {
            module_path = compiled.module_path;
        }
        permutations.push(HairPermutationMetrics {
            permutation_label: compiled.permutation_label,
            wgsl_bytes: compiled.wgsl_source.len(),
            spirv_words: compiled.report.spirv_words,
            msl_bytes: compiled.report.msl_out_bytes,
        });
    }
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let render_start = Instant::now();
    let geom = build_hair_dome_geometry();
    let hdr_bytes = u64::from(padded_bytes_per_row(width, 8)) * u64::from(height);
    let ldr_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);
    let mut arena = allocate_hair_arena(
        width,
        height,
        geom.vertex_bytes.len() as u64,
        geom.index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(HAIR_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(HAIR_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u2 = arena.alloc(HAIR_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb = arena.alloc(
        geom.vertex_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_ib = arena.alloc(geom.index_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(hdr_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(hdr_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r2 = arena.alloc(ldr_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let preset = HairPreset::IndigoViolet;
    let ar = render_hair_cpu_frame(
        width,
        height,
        preset,
        true,
        false,
        SCENE12_HDR_LIGHT_INTENSITY,
        1.0,
    );
    let dc = render_hair_cpu_frame(
        width,
        height,
        preset,
        false,
        false,
        SCENE12_HDR_LIGHT_INTENSITY,
        1.0,
    );
    let ldr = render_hair_cpu_frame(
        width,
        height,
        preset,
        false,
        true,
        SCENE12_LDR_HOT_LIGHT_INTENSITY,
        SCENE12_LDR_HOT_EXPOSURE,
    );
    let mut sat_255 = 0_u64;
    for px in &ldr {
        if (px[0] * 255.0).round() as u32 >= 255
            || (px[1] * 255.0).round() as u32 >= 255
            || (px[2] * 255.0).round() as u32 >= 255
        {
            sat_255 += 1;
        }
    }

    let mut digest_bytes = Vec::with_capacity(ar.len() * 48);
    for px in ar.iter().chain(&dc).chain(&ldr) {
        for c in px {
            digest_bytes.extend_from_slice(&c.to_bits().to_le_bytes());
        }
    }
    let digest = fnv1a_bytes(&digest_bytes);
    let leaked_bytes =
        finalize_arena_zero_leak(&mut arena, [h_r2, h_r1, h_r0, h_ib, h_vb, h_u2, h_u1, h_u0])?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene12_frames(
        &ar,
        &dc,
        &ldr,
        sat_255,
        width,
        height,
        geom.vertex_count,
        geom.index_count,
        module_path,
        preset.key().to_owned(),
        permutations,
        ExecutionBackendKind::HeadlessCiFallback,
        "deterministic_cpu_reference".to_owned(),
        cpu_fallback_driver_key(),
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
        digest,
    ))
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_lines)]
pub(crate) fn execute_scene12_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    driver_key: &str,
    width: u32,
    height: u32,
) -> Result<Scene12HairMarschnerReport, OffscreenError> {
    use wgpu::util::DeviceExt;

    use crate::wesl_common::readback_unpadded_texture;

    let _ = validate_dimensions(width, height)?;
    let compile_start = Instant::now();
    let compiled_ar = compile_hair_wesl(HairPermutation::AngelRingFull)
        .map_err(|err| OffscreenError::GpuExecution(format!("scene12 angel_ring_full: {err}")))?;
    let compiled_dc = compile_hair_wesl(HairPermutation::DesktopCardsHdr)
        .map_err(|err| OffscreenError::GpuExecution(format!("scene12 desktop_cards_hdr: {err}")))?;
    let compiled_ldr = compile_hair_wesl(HairPermutation::Webgl2CardsLdr)
        .map_err(|err| OffscreenError::GpuExecution(format!("scene12 webgl2_cards_ldr: {err}")))?;
    let compile_time_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    let permutations = vec![
        HairPermutationMetrics {
            permutation_label: compiled_ar.permutation_label.clone(),
            wgsl_bytes: compiled_ar.wgsl_source.len(),
            spirv_words: compiled_ar.report.spirv_words,
            msl_bytes: compiled_ar.report.msl_out_bytes,
        },
        HairPermutationMetrics {
            permutation_label: compiled_dc.permutation_label.clone(),
            wgsl_bytes: compiled_dc.wgsl_source.len(),
            spirv_words: compiled_dc.report.spirv_words,
            msl_bytes: compiled_dc.report.msl_out_bytes,
        },
        HairPermutationMetrics {
            permutation_label: compiled_ldr.permutation_label.clone(),
            wgsl_bytes: compiled_ldr.wgsl_source.len(),
            spirv_words: compiled_ldr.report.spirv_words,
            msl_bytes: compiled_ldr.report.msl_out_bytes,
        },
    ];

    let render_start = Instant::now();
    let geom = build_hair_dome_geometry();
    let hdr_row = padded_bytes_per_row(width, 8);
    let ldr_row = padded_bytes_per_row(width, 4);
    let hdr_readback_bytes = u64::from(hdr_row) * u64::from(height);
    let ldr_readback_bytes = u64::from(ldr_row) * u64::from(height);
    let depth_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);

    let mut arena = allocate_hair_arena(
        width,
        height,
        geom.vertex_bytes.len() as u64,
        geom.index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let h_u0 = arena.alloc(HAIR_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(HAIR_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u2 = arena.alloc(HAIR_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb = arena.alloc(
        geom.vertex_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_ib = arena.alloc(geom.index_bytes.len() as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_hdr = arena.alloc(hdr_readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_ldr = arena.alloc(ldr_readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_dep = arena.alloc(depth_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(hdr_readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(hdr_readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r2 = arena.alloc(ldr_readback_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene12-bgl"),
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
        label: Some("scene12-pl"),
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
            format: wgpu::VertexFormat::Float32x4,
        },
    ];

    let build_pipeline = |label: &str, wgsl: &str, format: wgpu::TextureFormat| {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(wgsl.to_owned().into()),
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: HAIR_VERTEX_STRIDE_BYTES as u64,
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
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };

    let pipe_ar = build_pipeline(
        "scene12-angel-ring-full",
        &compiled_ar.wgsl_source,
        wgpu::TextureFormat::Rgba16Float,
    );
    let pipe_dc = build_pipeline(
        "scene12-desktop-cards-hdr",
        &compiled_dc.wgsl_source,
        wgpu::TextureFormat::Rgba16Float,
    );
    let pipe_ldr = build_pipeline(
        "scene12-webgl2-cards-ldr",
        &compiled_ldr.wgsl_source,
        wgpu::TextureFormat::Rgba8Unorm,
    );

    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene12-vb"),
        contents: &geom.vertex_bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene12-ib"),
        contents: &geom.index_bytes,
        usage: wgpu::BufferUsages::INDEX,
    });

    let preset = HairPreset::IndigoViolet;
    let u_hdr = build_hair_uniforms(preset, width, height, SCENE12_HDR_LIGHT_INTENSITY, 1.0)?;
    let u_ldr = build_hair_uniforms(
        preset,
        width,
        height,
        SCENE12_LDR_HOT_LIGHT_INTENSITY,
        SCENE12_LDR_HOT_EXPOSURE,
    )?;
    let u_hdr_bytes = encode_hair_uniforms_le(&u_hdr);
    let u_ldr_bytes = encode_hair_uniforms_le(&u_ldr);

    let ub_hdr = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene12-u-hdr"),
        contents: &u_hdr_bytes,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let ub_ldr = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("scene12-u-ldr"),
        contents: &u_ldr_bytes,
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bg_hdr = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene12-bg-hdr"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: ub_hdr.as_entire_binding(),
        }],
    });
    let bg_ldr = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene12-bg-ldr"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: ub_ldr.as_entire_binding(),
        }],
    });

    let hdr_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene12-hdr-rgba16f"),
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
    let ldr_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene12-ldr-rgba8unorm"),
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
        label: Some("scene12-depth-f32"),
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
    let hdr_view = hdr_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let ldr_view = ldr_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let rb0 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene12-rb-angel-ring"),
        size: hdr_readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb1 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene12-rb-desktop-cards"),
        size: hdr_readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb2 = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene12-rb-webgl2-ldr"),
        size: ldr_readback_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene12-encoder"),
    });
    for (pipe, bg, tex, view, rb, row_bytes, label) in [
        (
            &pipe_ar,
            &bg_hdr,
            &hdr_tex,
            &hdr_view,
            &rb0,
            hdr_row,
            "scene12-pass-angel-ring-full",
        ),
        (
            &pipe_dc,
            &bg_hdr,
            &hdr_tex,
            &hdr_view,
            &rb1,
            hdr_row,
            "scene12-pass-desktop-cards-hdr",
        ),
        (
            &pipe_ldr,
            &bg_ldr,
            &ldr_tex,
            &ldr_view,
            &rb2,
            ldr_row,
            "scene12-pass-webgl2-cards-ldr",
        ),
    ] {
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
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
            pass.set_pipeline(pipe);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(0, bg, &[]);
            pass.draw_indexed(0..geom.index_count, 0, 0..1);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: rb,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes),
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
    let raw2 = readback_unpadded_texture(device, &rb2, width, height, 4)?;

    let mut digest_bytes = Vec::with_capacity(raw0.len() + raw1.len() + raw2.len());
    digest_bytes.extend_from_slice(&raw0);
    digest_bytes.extend_from_slice(&raw1);
    digest_bytes.extend_from_slice(&raw2);
    let digest = fnv1a_bytes(&digest_bytes);

    let ar = decode_rgba16f(&raw0);
    let dc = decode_rgba16f(&raw1);
    let (ldr, sat_255) = decode_rgba8_unorm(&raw2);

    drop(ub_hdr);
    drop(ub_ldr);
    drop(bg_hdr);
    drop(bg_ldr);
    drop(hdr_view);
    drop(ldr_view);
    drop(depth_view);
    drop(hdr_tex);
    drop(ldr_tex);
    drop(depth_tex);
    drop(rb0);
    drop(rb1);
    drop(rb2);

    let leaked_bytes = finalize_arena_zero_leak(
        &mut arena,
        [
            h_r2, h_r1, h_r0, h_dep, h_ldr, h_hdr, h_ib, h_vb, h_u2, h_u1, h_u0,
        ],
    )?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    Ok(audit_scene12_frames(
        &ar,
        &dc,
        &ldr,
        sat_255,
        width,
        height,
        geom.vertex_count,
        geom.index_count,
        compiled_ar.module_path,
        preset.key().to_owned(),
        permutations,
        backend_kind,
        adapter_name.to_owned(),
        driver_key.to_owned(),
        compile_time_ms,
        render_time_ms,
        leaked_bytes,
        digest,
    ))
}

/// Run Scene 12 on the best available live `wgpu 30.0.2` adapter (or headless CPU fallback).
pub fn run_scene12_hair_marschner_proof() -> Result<Scene12HairMarschnerReport, OffscreenError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(gpu) = crate::wesl_common::try_init_native_gpu() {
            return execute_scene12_on_gpu(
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
    execute_scene12_cpu_fallback(CANONICAL_CAPTURE_SIZE, CANONICAL_CAPTURE_SIZE)
}
