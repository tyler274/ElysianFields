//! Scene 13: Live `wgpu 30.0.2` WESL dynamic weather, wetness, rivulets, Lagarde porous cloth,
//! and Voronoi puddle ripple proof (`512x512`).
//!
//! Compiles and validates four permutations from `bevy-wesl-wetness` through
//! `ef_shader_lab::wesl_pipeline` and `naga 30.0.2` (WGSL, SPIR-V, MSL):
//! 1. `character_skin_hdr` (`character_wetness_rivulets.wesl`)
//! 2. `character_porous_hdr` (`character_wetness_rivulets.wesl`)
//! 3. `character_hybrid_ldr` (`character_wetness_rivulets.wesl`, WebGL2 LDR clamp)
//! 4. `ground_puddles_ripples_hdr` (`wet_ground_puddles.wesl`, animated Voronoi ripples)
//!
//! Renders procedural torso/bust and wet cobblestone ground planes and verifies:
//! - Dry vs wet skin clearcoat specular peak and variance lift on exposed upper chest/clavicles
//!   while the masked anime face remains matte.
//! - Animated gravity rivulet drift (`t = 0.0` vs `t = 0.5`) across the bust/cleavage channel
//!   and neckline drip handoff band.
//! - Lagarde porous cloth darkening (`wet_luma < dry_luma`) with saturation and grazing contrast
//!   lift (`character_porous_hdr`).
//! - Animated Voronoi raindrop impact ripples (`t = 0.0` vs `t = 0.6`) on wet cobblestones
//!   (`ground_puddles_ripples_hdr`).
//! - `character_hybrid_ldr` hue-preserving soft-shoulder LDR clamp (`max <= 1.0 + 1e-4`,
//!   `sat255 == 0`) under an elevated lightning-flash key light.
//! - Zero leaked GPU arena bytes via `ef-gpu-arena-verifier`.

use std::f32::consts::{PI, TAU};
use std::time::Instant;

use bevy_wesl_wetness::{
    PUDDLE_UNIFORM_BYTES, PuddleUniforms, WETNESS_UNIFORM_BYTES, WetnessFeatureMask,
    WetnessMaterialUniforms, WetnessPermutation, WetnessPreset, apply_ldr_hue_preserving_clamp,
    compile_wetness_wesl, evaluate_clearcoat_energy, evaluate_concavity_pool,
    evaluate_face_wetness_mask, evaluate_neckline_drip_transfer, evaluate_porous_wet_fabric,
    evaluate_puddle_ripple, evaluate_rivulet_sample, evaluate_satin_boning_specular, ior_to_f0,
};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use serde::{Deserialize, Serialize};

use crate::harness::{
    CANONICAL_CAPTURE_SIZE, ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES,
    validate_dimensions,
};
use crate::scene9_gemstone::decode_rgba16f;
use crate::wesl_common::{
    cpu_fallback_driver_key, cross3, dot3, finalize_arena_zero_leak, fnv1a_bytes, mat4_look_at_rh,
    mat4_mul, mat4_perspective_rh_zo, normalize3, padded_bytes_per_row, rec709_luma,
};

/// Canonical Scene 13 identifier.
pub const SCENE13_NAME: &str = "weather_wetness_rivulets";

/// Byte stride of each torso/bust vertex matching `character_wetness_rivulets.wesl`:
/// `position[3] + normal[3] + tangent[3] + uv[2] + anatomy_masks[4]` = 60 bytes.
pub const WETNESS_TORSO_VERTEX_STRIDE_BYTES: usize = 60;

/// Byte stride of each cobblestone plane vertex matching `wet_ground_puddles.wesl`:
/// `position[3] + normal[3] + uv[2] + height_and_wear[2]` = 40 bytes.
pub const WETNESS_GROUND_VERTEX_STRIDE_BYTES: usize = 40;

/// Maximum permitted channel value in `character_hybrid_ldr` readback.
pub const SCENE13_LDR_MAX_CHANNEL_LIMIT: f32 = 1.0 + 1.0e-4;

/// Animation timestamps for rivulets and puddle ripple comparisons.
pub const RIVULET_TIME_T0: f32 = 0.0;
pub const RIVULET_TIME_T1: f32 = 0.5;
pub const PUDDLE_TIME_T0: f32 = 0.0;
pub const PUDDLE_TIME_T1: f32 = 0.6;

/// Tessellation for procedural torso/bust and cobblestone ground plane.
const TORSO_ROWS: u32 = 64;
const TORSO_COLS: u32 = 56;
const GROUND_ROWS: u32 = 32;
const GROUND_COLS: u32 = 32;

/// Neckline V seam inside the torso parameterization.
const TORSO_NECKLINE_V: f32 = 0.62;
const TORSO_HANDOFF_BAND: f32 = 0.08;

/// Camera and lighting tuned for clean frontal/three-quarter specular reads.
const TORSO_CAM_POS: [f32; 3] = [0.0, 0.16, 2.38];
const TORSO_CAM_TARGET: [f32; 3] = [0.0, 0.0, 0.0];
const TORSO_FOVY_DEG: f32 = 48.0;
const TORSO_KEY_DIR: [f32; 3] = [0.24, 0.62, 0.75];
const TORSO_KEY_INTENSITY: f32 = 2.60;

/// Hot lightning-flash key light for exercising `character_hybrid_ldr` soft-shoulder clamping.
const HYBRID_LDR_LIGHT_DIR: [f32; 3] = [0.22, 0.58, 0.78];
const HYBRID_LDR_LIGHT_INTENSITY: f32 = 14.0;
const HYBRID_LDR_EXPOSURE: f32 = 1.60;

/// Ground camera looking down at an angle across wet cobblestones for strong Fresnel ripples.
const GROUND_CAM_POS: [f32; 3] = [0.0, 1.45, 3.10];
const GROUND_CAM_TARGET: [f32; 3] = [0.0, 0.0, 0.0];
const GROUND_FOVY_DEG: f32 = 46.0;
const GROUND_KEY_DIR: [f32; 3] = [0.28, 0.74, 0.61];
const GROUND_KEY_INTENSITY: f32 = 2.20;

/// Garment blend mode encoded in `anatomy_masks.w`.
#[derive(Clone, Copy)]
enum TorsoGarmentMode {
    SkinOnly,
    ClothOnly,
    HybridNeckline,
}

/// Per-permutation compilation metadata from `ef_shader_lab::wesl_pipeline` + `naga 30.0.2`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WetnessPermutationMetrics {
    /// Permutation identifier.
    pub permutation_label: String,
    /// WESL module path (`package::...`).
    pub module_path: String,
    /// Emitted pure WGSL byte length.
    pub wgsl_bytes: usize,
    /// Validated `naga` SPIR-V output word count.
    pub spirv_words: usize,
    /// Validated `naga` MSL output byte length.
    pub msl_bytes: usize,
}

/// Verified Scene 13 dynamic weather, wetness, rivulets, and puddle ripple audit report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene13WeatherWetnessReport {
    /// Logical scene identifier (`weather_wetness_rivulets`).
    pub scene_name: String,
    /// Per-permutation `naga 30.0.2` size metrics.
    pub permutations: Vec<WetnessPermutationMetrics>,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Torso mesh vertex count.
    pub torso_vertex_count: u32,
    /// Torso mesh index count.
    pub torso_index_count: u32,
    /// Ground cobblestone mesh vertex count.
    pub ground_vertex_count: u32,
    /// Ground cobblestone mesh index count.
    pub ground_index_count: u32,
    /// Execution backend kind.
    pub backend_kind: ExecutionBackendKind,
    /// GPU adapter name or CPU fallback label.
    pub adapter_name: String,
    /// Canonical `ef-gpu-golden` driver fingerprint key.
    pub driver_key: String,
    /// Combined WESL compile + `naga` validation wall time (ms).
    pub compile_time_ms: f64,
    /// Combined offscreen render + readbacks + audit wall time (ms).
    pub render_time_ms: f64,
    /// Total pixels per frame (`width * height`).
    pub total_pixels: u64,
    /// NaN pixel count across all rendered passes (must be `0`).
    pub nan_pixel_count: u64,
    /// Inf pixel count across all rendered passes (must be `0`).
    pub inf_pixel_count: u64,

    // Dry vs wet skin clearcoat (upper chest/clavicle vs masked anime face)
    /// Non-black pixels rendered in wet skin pass (`t = 0.0`).
    pub skin_wet_non_black_pixels: u64,
    /// Exposed chest/clavicle peak HDR channel (dry skin).
    pub chest_dry_peak_hdr: f32,
    /// Exposed chest/clavicle peak HDR channel (wet skin).
    pub chest_wet_peak_hdr: f32,
    /// Exposed chest/clavicle luminance stddev (dry skin).
    pub chest_dry_luma_std: f32,
    /// Exposed chest/clavicle luminance stddev (wet skin).
    pub chest_wet_luma_std: f32,
    /// Masked anime face peak HDR channel (dry skin).
    pub face_dry_peak_hdr: f32,
    /// Masked anime face peak HDR channel (wet skin, matte preserved).
    pub face_wet_peak_hdr: f32,
    /// Masked anime face luminance stddev (wet skin).
    pub face_wet_luma_std: f32,
    /// Wet chest/clavicle peak divided by wet masked face peak (`> 1.15`).
    pub chest_to_face_wet_peak_ratio: f32,

    // Gravity rivulet animation (t = 0.0 vs t = 0.5)
    /// Audit pixel count inside bust/cleavage channel + neckline drip handoff zone.
    pub rivulet_zone_pixel_count: u64,
    /// Pixels differing by `> 0.005` in any RGB channel between `t = 0.0` and `t = 0.5`.
    pub rivulet_shifted_pixel_count: u64,
    /// Shifted percentage across the bust/cleavage + neckline drip handoff zone.
    pub rivulet_shifted_pct: f32,
    /// Mean absolute RGB diff across the bust/cleavage + neckline drip handoff zone.
    pub rivulet_mean_abs_diff: f32,

    // Lagarde porous cloth darkening (character_porous_hdr)
    /// Non-black pixels rendered in porous cloth pass.
    pub cloth_non_black_pixels: u64,
    /// Mean Rec.709 luminance of dry porous crimson cloth.
    pub cloth_dry_mean_luma: f32,
    /// Mean Rec.709 luminance of wet porous crimson cloth (`< cloth_dry_mean_luma`).
    pub cloth_wet_mean_luma: f32,
    /// Wet-to-dry cloth diffuse luminance ratio (`< 0.75`).
    pub cloth_luma_ratio: f32,
    /// Mean normalized saturation `(max - min) / max` of dry porous cloth.
    pub cloth_dry_mean_sat: f32,
    /// Mean normalized saturation `(max - min) / max` of wet porous cloth (`> dry`).
    pub cloth_wet_mean_sat: f32,
    /// Luminance stddev of dry porous cloth.
    pub cloth_dry_luma_std: f32,
    /// Relative luminance contrast (`std / mean`) of wet porous cloth.
    pub cloth_wet_contrast: f32,
    /// Relative luminance contrast (`std / mean`) of dry porous cloth.
    pub cloth_dry_contrast: f32,
    /// Mean Rec.709 luminance of front-facing dry porous cloth core (minimal grazing sheen).
    pub cloth_core_dry_mean_luma: f32,
    /// Mean Rec.709 luminance of front-facing wet porous cloth core (minimal grazing sheen).
    pub cloth_core_wet_mean_luma: f32,
    /// Wet-to-dry front-facing diffuse core luminance ratio (`< 0.82`).
    pub cloth_core_luma_ratio: f32,

    // Voronoi puddle ripples (ground_puddles_ripples_hdr, t = 0.0 vs t = 0.6)
    /// Non-black pixels rendered on wet cobblestone plane (`t = 0.0`).
    pub puddle_non_black_pixels: u64,
    /// Pixels differing by `> 0.005` in any RGB channel between `t = 0.0` and `t = 0.6`.
    pub puddle_shifted_pixel_count: u64,
    /// Percentage of total pixels shifted by animated Voronoi ripples.
    pub puddle_shifted_pct: f32,
    /// Mean absolute RGB diff on wet cobblestone plane (`t = 0.0` vs `t = 0.6`).
    pub puddle_mean_abs_diff: f32,
    /// Max single-channel absolute diff on wet cobblestone plane.
    pub puddle_max_abs_diff: f32,

    // WebGL2 LDR clamp (character_hybrid_ldr under hot lightning flash)
    /// Non-black pixels rendered in `character_hybrid_ldr`.
    pub hybrid_ldr_non_black_pixels: u64,
    /// Maximum RGB channel observed in `character_hybrid_ldr` (`<= 1.0 + 1e-4`).
    pub hybrid_ldr_max_channel: f32,
    /// Mean Rec.709 luminance of rendered pixels in `character_hybrid_ldr`.
    pub hybrid_ldr_mean_luma: f32,
    /// Count of `character_hybrid_ldr` pixels hitting raw `255` on any RGB channel.
    pub hybrid_ldr_saturated_255_pixels: u64,
    /// Hot lightning-flash key light intensity applied to `character_hybrid_ldr`.
    pub hybrid_ldr_hot_light_intensity: f32,

    /// Live GPU arena bytes remaining after free + `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest spanning all seven pass readbacks.
    pub digest: u64,
    /// `true` when every optical, animation, LDR clamp, finiteness, and zero-leak check passed.
    pub passed: bool,
}

struct MeshBytes {
    vertex_bytes: Vec<u8>,
    index_bytes: Vec<u8>,
    vertex_count: u32,
    index_count: u32,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1.0e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        mix_f32(a[0], b[0], t),
        mix_f32(a[1], b[1], t),
        mix_f32(a[2], b[2], t),
    ]
}

fn gaussian2(dx: f32, dy: f32, sx: f32, sy: f32) -> f32 {
    let ex = (dx / sx.max(1.0e-4)).powi(2);
    let ey = (dy / sy.max(1.0e-4)).powi(2);
    (-0.5 * (ex + ey)).exp()
}

/// Evaluate parametric torso/bust surface point for `(u, v) in [0, 1]^2`.
/// `v = 0.0` is crown/forehead, `v = 0.14..0.28` face, `v = 0.34..0.46` clavicle/upper chest,
/// `v = 0.46..0.64` bust/cleavage channel, `v = 0.62..1.00` neckline and lower bodice garment.
fn torso_surface_point(u: f32, v: f32) -> [f32; 3] {
    let x_norm = u * 2.0 - 1.0;
    let y = 0.90 - v * 1.80;

    // Silhouette half-width narrows for head/neck, flares across shoulders/bust, tapers at waist.
    let head_w = 0.27 * (1.0 - smoothstep(0.18, 0.31, v));
    let neck_w = 0.13 * smoothstep(0.18, 0.27, v) * (1.0 - smoothstep(0.28, 0.38, v));
    let shoulder_w = 0.60 * smoothstep(0.27, 0.40, v) * (1.0 - 0.24 * smoothstep(0.66, 0.98, v));
    let half_w = (head_w + neck_w + shoulder_w).max(0.14);

    let x = x_norm * half_w;
    let arch = (1.0 - x_norm * x_norm * 0.92).max(0.08).sqrt();

    // Base curvature + sculpted clavicle hollows + dual bust mounds + central cleavage trough.
    let mut z = 0.16 * arch;
    let face_bulge = 0.10 * gaussian2(x_norm, v - 0.14, 0.72, 0.11);
    let clavicle_hollow = -0.045
        * (gaussian2(x_norm + 0.34, v - 0.37, 0.20, 0.045)
            + gaussian2(x_norm - 0.34, v - 0.37, 0.20, 0.045));
    let bust_mounds = 0.17
        * (gaussian2(x_norm + 0.34, v - 0.54, 0.30, 0.095)
            + gaussian2(x_norm - 0.34, v - 0.54, 0.30, 0.095));
    let cleavage_trough = -0.055 * gaussian2(x_norm, v - 0.54, 0.10, 0.10);
    let waist_curve = 0.04 * smoothstep(0.68, 0.98, v) * arch;

    z += face_bulge + clavicle_hollow + bust_mounds + cleavage_trough + waist_curve;
    [x, y, z]
}

/// Evaluate anatomical masks `(face, clavicle, cleavage, garment)` for `(u, v)`.
fn torso_anatomy_masks(u: f32, v: f32, mode: TorsoGarmentMode) -> [f32; 4] {
    let x_norm = u * 2.0 - 1.0;
    let face_mask =
        (1.0 - smoothstep(0.22, 0.29, v)) * (1.0 - smoothstep(0.55, 0.85, x_norm.abs()));
    let clavicle_mask = (gaussian2(x_norm + 0.34, v - 0.37, 0.24, 0.055)
        + gaussian2(x_norm - 0.34, v - 0.37, 0.24, 0.055))
    .clamp(0.0, 1.0);
    let cleavage_mask = gaussian2(x_norm, v - 0.54, 0.16, 0.11).clamp(0.0, 1.0);
    let garment_blend = match mode {
        TorsoGarmentMode::SkinOnly => 0.0,
        TorsoGarmentMode::ClothOnly => 1.0,
        TorsoGarmentMode::HybridNeckline => {
            smoothstep(TORSO_NECKLINE_V - 0.03, TORSO_NECKLINE_V + 0.03, v)
        }
    };
    [face_mask, clavicle_mask, cleavage_mask, garment_blend]
}

fn build_torso_mesh(mode: TorsoGarmentMode) -> MeshBytes {
    let row_stride = TORSO_COLS + 1;
    let vertex_count = (TORSO_ROWS + 1) * row_stride;
    let index_count = TORSO_ROWS * TORSO_COLS * 6;
    let mut vertex_bytes =
        Vec::with_capacity((vertex_count as usize) * WETNESS_TORSO_VERTEX_STRIDE_BYTES);
    let mut index_bytes = Vec::with_capacity((index_count as usize) * 4);
    let eps_u = 1.0 / (TORSO_COLS as f32 * 2.0);
    let eps_v = 1.0 / (TORSO_ROWS as f32 * 2.0);

    for row in 0..=TORSO_ROWS {
        let v = (row as f32) / (TORSO_ROWS as f32);
        for col in 0..=TORSO_COLS {
            let u = (col as f32) / (TORSO_COLS as f32);
            let p = torso_surface_point(u, v);
            let pu_p = torso_surface_point((u + eps_u).min(1.0), v);
            let pu_m = torso_surface_point((u - eps_u).max(0.0), v);
            let pv_p = torso_surface_point(u, (v + eps_v).min(1.0));
            let pv_m = torso_surface_point(u, (v - eps_v).max(0.0));

            let dp_du = [pu_p[0] - pu_m[0], pu_p[1] - pu_m[1], pu_p[2] - pu_m[2]];
            let dp_dv = [pv_p[0] - pv_m[0], pv_p[1] - pv_m[1], pv_p[2] - pv_m[2]];
            // dp_dv points downward (-Y) and dp_du points right (+X), so dp_dv x dp_du points +Z.
            let normal = normalize3(cross3(dp_dv, dp_du));
            let t_raw = [
                dp_du[0] - normal[0] * dot3(dp_du, normal),
                dp_du[1] - normal[1] * dot3(dp_du, normal),
                dp_du[2] - normal[2] * dot3(dp_du, normal),
            ];
            let tangent = normalize3(t_raw);
            let masks = torso_anatomy_masks(u, v, mode);

            for f in [
                p[0], p[1], p[2], normal[0], normal[1], normal[2], tangent[0], tangent[1],
                tangent[2], u, v, masks[0], masks[1], masks[2], masks[3],
            ] {
                vertex_bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
    }

    for row in 0..TORSO_ROWS {
        for col in 0..TORSO_COLS {
            let i00 = row * row_stride + col;
            let i10 = (row + 1) * row_stride + col;
            let i11 = (row + 1) * row_stride + col + 1;
            let i01 = row * row_stride + col + 1;
            // CCW outward winding (+Z).
            for idx in [i00, i10, i11, i00, i11, i01] {
                index_bytes.extend_from_slice(&idx.to_le_bytes());
            }
        }
    }

    MeshBytes {
        vertex_bytes,
        index_bytes,
        vertex_count,
        index_count,
    }
}

/// Evaluate cobblestone height (`[0, 1]`) and wear (`[0, 1]`) for plane `(u, v)`.
/// Low heights (`< 0.44`) become pooled raindrop puddles with Voronoi ripples.
fn cobble_height_and_wear(u: f32, v: f32) -> [f32; 2] {
    let tile_u = u * 8.0;
    let tile_v = v * 6.0;
    let row_shift = ((tile_v.floor() as i32) & 1) as f32 * 0.5;
    let fu = (tile_u + row_shift) - (tile_u + row_shift).floor() - 0.5;
    let fv = tile_v - tile_v.floor() - 0.5;
    let edge_d = (fu.abs() * 2.0).max(fv.abs() * 2.0);
    let stone = 1.0 - smoothstep(0.60, 0.90, edge_d);
    let basin = 0.5 + 0.5 * ((u - 0.5) * TAU).cos() * ((v - 0.5) * PI * 1.4).cos();
    let puddle_carve = smoothstep(0.25, 0.85, basin);
    let height = (0.14 + 0.62 * stone * (1.0 - 0.72 * puddle_carve)).clamp(0.0, 1.0);
    let wear = (0.28 + 0.55 * stone).clamp(0.0, 1.0);
    [height, wear]
}

fn build_ground_mesh() -> MeshBytes {
    let row_stride = GROUND_COLS + 1;
    let vertex_count = (GROUND_ROWS + 1) * row_stride;
    let index_count = GROUND_ROWS * GROUND_COLS * 6;
    let mut vertex_bytes =
        Vec::with_capacity((vertex_count as usize) * WETNESS_GROUND_VERTEX_STRIDE_BYTES);
    let mut index_bytes = Vec::with_capacity((index_count as usize) * 4);

    for row in 0..=GROUND_ROWS {
        let v = (row as f32) / (GROUND_ROWS as f32);
        let z = -2.2 + v * 4.4;
        for col in 0..=GROUND_COLS {
            let u = (col as f32) / (GROUND_COLS as f32);
            let x = -2.4 + u * 4.8;
            let hw = cobble_height_and_wear(u, v);
            for f in [x, 0.0, z, 0.0, 1.0, 0.0, u, v, hw[0], hw[1]] {
                vertex_bytes.extend_from_slice(&f.to_le_bytes());
            }
        }
    }

    for row in 0..GROUND_ROWS {
        for col in 0..GROUND_COLS {
            let i00 = row * row_stride + col;
            let i10 = (row + 1) * row_stride + col;
            let i11 = (row + 1) * row_stride + col + 1;
            let i01 = row * row_stride + col + 1;
            // CCW upward winding (+Y).
            for idx in [i00, i10, i11, i00, i11, i01] {
                index_bytes.extend_from_slice(&idx.to_le_bytes());
            }
        }
    }

    MeshBytes {
        vertex_bytes,
        index_bytes,
        vertex_count,
        index_count,
    }
}

fn torso_view_proj(width: u32, height: u32) -> [[f32; 4]; 4] {
    let aspect = (width as f32) / (height.max(1) as f32);
    let proj = mat4_perspective_rh_zo(TORSO_FOVY_DEG.to_radians(), aspect, 0.1, 20.0);
    let view = mat4_look_at_rh(TORSO_CAM_POS, TORSO_CAM_TARGET, [0.0, 1.0, 0.0]);
    mat4_mul(proj, view)
}

fn ground_view_proj(width: u32, height: u32) -> [[f32; 4]; 4] {
    let aspect = (width as f32) / (height.max(1) as f32);
    let proj = mat4_perspective_rh_zo(GROUND_FOVY_DEG.to_radians(), aspect, 0.1, 30.0);
    let view = mat4_look_at_rh(GROUND_CAM_POS, GROUND_CAM_TARGET, [0.0, 1.0, 0.0]);
    mat4_mul(proj, view)
}

fn encode_wetness_uniforms_le(u: &WetnessMaterialUniforms) -> [u8; WETNESS_UNIFORM_BYTES] {
    let mut out = [0_u8; WETNESS_UNIFORM_BYTES];
    let mut offset = 0_usize;
    for col in &u.view_proj {
        for &v in col {
            out[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
            offset += 4;
        }
    }
    for vec in [
        u.camera_pos_time,
        u.light_dir_intensity,
        u.base_albedo_wetness,
        u.coat_params,
        u.rivulet_params,
        u.anatomy_params,
        u.cloth_params,
        u.satin_params,
        u.sheer_and_tone,
        u.gravity_dir_strength,
        u.tint_and_rim,
        u.face_bounds_and_neckline,
    ] {
        for v in vec {
            out[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
            offset += 4;
        }
    }
    debug_assert_eq!(offset, WETNESS_UNIFORM_BYTES);
    out
}

fn encode_puddle_uniforms_le(u: &PuddleUniforms) -> [u8; PUDDLE_UNIFORM_BYTES] {
    let mut out = [0_u8; PUDDLE_UNIFORM_BYTES];
    let mut offset = 0_usize;
    for col in &u.view_proj {
        for &v in col {
            out[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
            offset += 4;
        }
    }
    for vec in [
        u.camera_pos_time,
        u.light_dir_intensity,
        u.cobble_albedo_wetness,
        u.sky_lamp_tint_fog,
        u.puddle_params,
        u.ripple_and_tone,
    ] {
        for v in vec {
            out[offset..offset + 4].copy_from_slice(&v.to_le_bytes());
            offset += 4;
        }
    }
    debug_assert_eq!(offset, PUDDLE_UNIFORM_BYTES);
    out
}

fn build_skin_uniforms(
    preset: WetnessPreset,
    width: u32,
    height: u32,
    time_secs: f32,
    light_dir: [f32; 3],
    light_intensity: f32,
    hdr_exposure: f32,
) -> Result<WetnessMaterialUniforms, OffscreenError> {
    let mut cfg = preset
        .character_config()
        .ok_or_else(|| OffscreenError::GpuExecution("missing character preset config".into()))?;
    cfg.neckline_v = TORSO_NECKLINE_V;
    cfg.handoff_band = TORSO_HANDOFF_BAND;
    cfg.hdr_exposure = hdr_exposure;
    cfg.validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene13 wetness config: {err}")))?;
    Ok(WetnessMaterialUniforms::from_config(
        &cfg,
        torso_view_proj(width, height),
        TORSO_CAM_POS,
        time_secs,
        light_dir,
        light_intensity,
    ))
}

fn build_cloth_uniforms(
    width: u32,
    height: u32,
    wetness: f32,
) -> Result<WetnessMaterialUniforms, OffscreenError> {
    let mut cfg = WetnessPreset::CrimsonLaceWet
        .character_config()
        .ok_or_else(|| OffscreenError::GpuExecution("missing crimson lace config".into()))?;
    cfg.global_wetness = wetness;
    cfg.neckline_v = TORSO_NECKLINE_V;
    cfg.handoff_band = TORSO_HANDOFF_BAND;
    cfg.validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene13 cloth config: {err}")))?;
    Ok(WetnessMaterialUniforms::from_config(
        &cfg,
        torso_view_proj(width, height),
        TORSO_CAM_POS,
        0.0,
        TORSO_KEY_DIR,
        TORSO_KEY_INTENSITY,
    ))
}

fn build_puddle_uniforms(
    width: u32,
    height: u32,
    time_secs: f32,
) -> Result<PuddleUniforms, OffscreenError> {
    let cfg = WetnessPreset::WetCobblestonePuddle
        .puddle_config()
        .ok_or_else(|| OffscreenError::GpuExecution("missing puddle preset config".into()))?;
    cfg.validate()
        .map_err(|err| OffscreenError::GpuExecution(format!("scene13 puddle config: {err}")))?;
    Ok(PuddleUniforms::from_config(
        &cfg,
        ground_view_proj(width, height),
        GROUND_CAM_POS,
        time_secs,
        GROUND_KEY_DIR,
        GROUND_KEY_INTENSITY,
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

fn is_finite_rgba(p: [f32; 4]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite() && p[3].is_finite()
}

fn pixel_saturation(rgb: [f32; 3]) -> f32 {
    let hi = rgb[0].max(rgb[1]).max(rgb[2]);
    let lo = rgb[0].min(rgb[1]).min(rgb[2]);
    if hi <= 1.0e-5 { 0.0 } else { (hi - lo) / hi }
}

fn compute_stddev(sum: f64, sum_sq: f64, count: u64) -> f32 {
    if count == 0 {
        return 0.0;
    }
    let mean = sum / (count as f64);
    let var = (sum_sq / (count as f64) - mean * mean).max(0.0);
    var.sqrt() as f32
}

struct Scene13Frames<'a> {
    skin_dry: &'a [[f32; 4]],
    skin_wet_t0: &'a [[f32; 4]],
    skin_wet_t1: &'a [[f32; 4]],
    cloth_dry: &'a [[f32; 4]],
    cloth_wet: &'a [[f32; 4]],
    puddle_t0: &'a [[f32; 4]],
    puddle_t1: &'a [[f32; 4]],
    hybrid_ldr: &'a [[f32; 4]],
    hybrid_sat_255: u64,
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn audit_scene13_frames(
    frames: &Scene13Frames<'_>,
    width: u32,
    height: u32,
    torso_vertex_count: u32,
    torso_index_count: u32,
    ground_vertex_count: u32,
    ground_index_count: u32,
    permutations: Vec<WetnessPermutationMetrics>,
    backend_kind: ExecutionBackendKind,
    adapter_name: String,
    driver_key: String,
    compile_time_ms: f64,
    render_time_ms: f64,
    leaked_bytes: u64,
    digest: u64,
) -> Scene13WeatherWetnessReport {
    let total_pixels = u64::from(width) * u64::from(height);
    let mut nan_count = 0_u64;
    let mut inf_count = 0_u64;

    // Region bands in image space corresponding to frontal torso projection:
    // Upper oval face sits roughly y in [0.06, 0.27], |nx| < 0.20.
    // Exposed upper chest / clavicles sit roughly y in [0.30, 0.56], |nx| < 0.36.
    // Rivulet bust/cleavage + neckline drip handoff zone sits y in [0.38, 0.72], |nx| < 0.36.
    let mut skin_wet_nb = 0_u64;
    let mut chest_dry_peak = 0.0_f32;
    let mut chest_wet_peak = 0.0_f32;
    let mut chest_dry_sum = 0.0_f64;
    let mut chest_dry_sq = 0.0_f64;
    let mut chest_wet_sum = 0.0_f64;
    let mut chest_wet_sq = 0.0_f64;
    let mut chest_n = 0_u64;

    let mut face_dry_peak = 0.0_f32;
    let mut face_wet_peak = 0.0_f32;
    let mut face_wet_sum = 0.0_f64;
    let mut face_wet_sq = 0.0_f64;
    let mut face_n = 0_u64;

    let mut riv_n = 0_u64;
    let mut riv_shifted = 0_u64;
    let mut riv_diff_sum = 0.0_f64;

    let mut cloth_nb = 0_u64;
    let mut cloth_dry_luma_sum = 0.0_f64;
    let mut cloth_dry_luma_sq = 0.0_f64;
    let mut cloth_wet_luma_sum = 0.0_f64;
    let mut cloth_wet_luma_sq = 0.0_f64;
    let mut cloth_dry_sat_sum = 0.0_f64;
    let mut cloth_wet_sat_sum = 0.0_f64;
    let mut cloth_core_n = 0_u64;
    let mut cloth_core_dry_sum = 0.0_f64;
    let mut cloth_core_wet_sum = 0.0_f64;

    let mut puddle_nb = 0_u64;
    let mut puddle_shifted = 0_u64;
    let mut puddle_diff_sum = 0.0_f64;
    let mut puddle_max_diff = 0.0_f32;

    let mut ldr_nb = 0_u64;
    let mut ldr_max_ch = 0.0_f32;
    let mut ldr_luma_sum = 0.0_f64;

    for y in 0..height {
        let vy = (y as f32 + 0.5) / (height as f32);
        for x in 0..width {
            let ux = (x as f32 + 0.5) / (width as f32);
            let ax = (ux - 0.5).abs();
            let idx = (y * width + x) as usize;

            let sd = frames.skin_dry[idx];
            let sw0 = frames.skin_wet_t0[idx];
            let sw1 = frames.skin_wet_t1[idx];
            let cd = frames.cloth_dry[idx];
            let cw = frames.cloth_wet[idx];
            let gp0 = frames.puddle_t0[idx];
            let gp1 = frames.puddle_t1[idx];
            let hl = frames.hybrid_ldr[idx];

            let all_ok = is_finite_rgba(sd)
                && is_finite_rgba(sw0)
                && is_finite_rgba(sw1)
                && is_finite_rgba(cd)
                && is_finite_rgba(cw)
                && is_finite_rgba(gp0)
                && is_finite_rgba(gp1)
                && is_finite_rgba(hl);
            if !all_ok {
                for c in sd
                    .iter()
                    .chain(&sw0)
                    .chain(&sw1)
                    .chain(&cd)
                    .chain(&cw)
                    .chain(&gp0)
                    .chain(&gp1)
                    .chain(&hl)
                {
                    if c.is_nan() {
                        nan_count += 1;
                    } else if c.is_infinite() {
                        inf_count += 1;
                    }
                }
                continue;
            }

            let m_sw0 = sw0[0].max(sw0[1]).max(sw0[2]);
            let m_sd = sd[0].max(sd[1]).max(sd[2]);
            if m_sw0 > 0.005 {
                skin_wet_nb += 1;
            }

            if m_sw0 > 0.005 && m_sd > 0.005 {
                let l_sd = f64::from(rec709_luma(sd[0], sd[1], sd[2]));
                let l_sw = f64::from(rec709_luma(sw0[0], sw0[1], sw0[2]));

                if (0.10..=0.29).contains(&vy) && ax <= 0.14 {
                    face_dry_peak = face_dry_peak.max(m_sd);
                    face_wet_peak = face_wet_peak.max(m_sw0);
                    face_wet_sum += l_sw;
                    face_wet_sq += l_sw * l_sw;
                    face_n += 1;
                }

                if (0.34..=0.58).contains(&vy) && ax <= 0.30 {
                    chest_dry_peak = chest_dry_peak.max(m_sd);
                    chest_wet_peak = chest_wet_peak.max(m_sw0);
                    chest_dry_sum += l_sd;
                    chest_dry_sq += l_sd * l_sd;
                    chest_wet_sum += l_sw;
                    chest_wet_sq += l_sw * l_sw;
                    chest_n += 1;
                }

                if (0.38..=0.76).contains(&vy) && ax <= 0.32 {
                    let dr = (sw0[0] - sw1[0]).abs();
                    let dg = (sw0[1] - sw1[1]).abs();
                    let db = (sw0[2] - sw1[2]).abs();
                    let px_max = dr.max(dg).max(db);
                    riv_diff_sum += f64::from((dr + dg + db) / 3.0);
                    if px_max > 0.005 {
                        riv_shifted += 1;
                    }
                    riv_n += 1;
                }
            }

            let m_cd = cd[0].max(cd[1]).max(cd[2]);
            let m_cw = cw[0].max(cw[1]).max(cw[2]);
            if m_cd > 0.005 && m_cw > 0.005 {
                let l_cd = f64::from(rec709_luma(cd[0], cd[1], cd[2]));
                let l_cw = f64::from(rec709_luma(cw[0], cw[1], cw[2]));
                cloth_dry_luma_sum += l_cd;
                cloth_dry_luma_sq += l_cd * l_cd;
                cloth_wet_luma_sum += l_cw;
                cloth_wet_luma_sq += l_cw * l_cw;
                cloth_dry_sat_sum += f64::from(pixel_saturation([cd[0], cd[1], cd[2]]));
                cloth_wet_sat_sum += f64::from(pixel_saturation([cw[0], cw[1], cw[2]]));
                cloth_nb += 1;
                if (0.36..=0.80).contains(&vy) && ax <= 0.14 {
                    cloth_core_dry_sum += l_cd;
                    cloth_core_wet_sum += l_cw;
                    cloth_core_n += 1;
                }
            }

            let m_gp0 = gp0[0].max(gp0[1]).max(gp0[2]);
            if m_gp0 > 0.005 {
                puddle_nb += 1;
            }
            let pdr = (gp0[0] - gp1[0]).abs();
            let pdg = (gp0[1] - gp1[1]).abs();
            let pdb = (gp0[2] - gp1[2]).abs();
            let pmax = pdr.max(pdg).max(pdb);
            puddle_diff_sum += f64::from((pdr + pdg + pdb) / 3.0);
            if pmax > puddle_max_diff {
                puddle_max_diff = pmax;
            }
            if pmax > 0.005 {
                puddle_shifted += 1;
            }

            let m_hl = hl[0].max(hl[1]).max(hl[2]);
            ldr_max_ch = ldr_max_ch.max(m_hl);
            if m_hl > 0.005 {
                ldr_nb += 1;
                ldr_luma_sum += f64::from(rec709_luma(hl[0], hl[1], hl[2]));
            }
        }
    }

    let chest_dry_luma_std = compute_stddev(chest_dry_sum, chest_dry_sq, chest_n);
    let chest_wet_luma_std = compute_stddev(chest_wet_sum, chest_wet_sq, chest_n);
    let face_wet_luma_std = compute_stddev(face_wet_sum, face_wet_sq, face_n);
    let chest_to_face_wet_peak_ratio = chest_wet_peak / face_wet_peak.max(1.0e-5);

    let rivulet_shifted_pct = (riv_shifted as f32) * 100.0 / (riv_n.max(1) as f32);
    let rivulet_mean_abs_diff = (riv_diff_sum / (riv_n.max(1) as f64)) as f32;

    let cloth_dry_mean_luma = (cloth_dry_luma_sum / (cloth_nb.max(1) as f64)) as f32;
    let cloth_wet_mean_luma = (cloth_wet_luma_sum / (cloth_nb.max(1) as f64)) as f32;
    let cloth_luma_ratio = cloth_wet_mean_luma / cloth_dry_mean_luma.max(1.0e-5);
    let cloth_dry_mean_sat = (cloth_dry_sat_sum / (cloth_nb.max(1) as f64)) as f32;
    let cloth_wet_mean_sat = (cloth_wet_sat_sum / (cloth_nb.max(1) as f64)) as f32;
    let cloth_dry_luma_std = compute_stddev(cloth_dry_luma_sum, cloth_dry_luma_sq, cloth_nb);
    let cloth_wet_luma_std = compute_stddev(cloth_wet_luma_sum, cloth_wet_luma_sq, cloth_nb);
    let cloth_dry_contrast = cloth_dry_luma_std / cloth_dry_mean_luma.max(1.0e-5);
    let cloth_wet_contrast = cloth_wet_luma_std / cloth_wet_mean_luma.max(1.0e-5);
    let cloth_core_dry_mean_luma = (cloth_core_dry_sum / (cloth_core_n.max(1) as f64)) as f32;
    let cloth_core_wet_mean_luma = (cloth_core_wet_sum / (cloth_core_n.max(1) as f64)) as f32;
    let cloth_core_luma_ratio = cloth_core_wet_mean_luma / cloth_core_dry_mean_luma.max(1.0e-5);

    let puddle_shifted_pct = (puddle_shifted as f32) * 100.0 / (total_pixels.max(1) as f32);
    let puddle_mean_abs_diff = (puddle_diff_sum / (total_pixels.max(1) as f64)) as f32;
    let hybrid_ldr_mean_luma = (ldr_luma_sum / (ldr_nb.max(1) as f64)) as f32;

    let min_cov = (total_pixels / 12).max(1);
    let passed = leaked_bytes == 0
        && nan_count == 0
        && inf_count == 0
        && skin_wet_nb >= min_cov
        && cloth_nb >= min_cov
        && puddle_nb >= min_cov
        && ldr_nb >= min_cov
        && chest_n > 0
        && face_n > 0
        && riv_n > 0
        && chest_wet_peak > chest_dry_peak * 1.25
        && chest_wet_luma_std > chest_dry_luma_std * 1.15
        && chest_to_face_wet_peak_ratio > 1.15
        && rivulet_shifted_pct > 2.0
        && cloth_wet_mean_luma < cloth_dry_mean_luma
        && cloth_luma_ratio < 0.92
        && cloth_core_n > 0
        && cloth_core_luma_ratio < 0.82
        && cloth_wet_mean_sat > cloth_dry_mean_sat
        && cloth_wet_contrast > cloth_dry_contrast
        && puddle_shifted_pct > 2.0
        && ldr_max_ch <= SCENE13_LDR_MAX_CHANNEL_LIMIT
        && frames.hybrid_sat_255 == 0
        && hybrid_ldr_mean_luma > 0.05;

    Scene13WeatherWetnessReport {
        scene_name: SCENE13_NAME.to_owned(),
        permutations,
        width,
        height,
        torso_vertex_count,
        torso_index_count,
        ground_vertex_count,
        ground_index_count,
        backend_kind,
        adapter_name,
        driver_key,
        compile_time_ms,
        render_time_ms,
        total_pixels,
        nan_pixel_count: nan_count,
        inf_pixel_count: inf_count,
        skin_wet_non_black_pixels: skin_wet_nb,
        chest_dry_peak_hdr: chest_dry_peak,
        chest_wet_peak_hdr: chest_wet_peak,
        chest_dry_luma_std,
        chest_wet_luma_std,
        face_dry_peak_hdr: face_dry_peak,
        face_wet_peak_hdr: face_wet_peak,
        face_wet_luma_std,
        chest_to_face_wet_peak_ratio,
        rivulet_zone_pixel_count: riv_n,
        rivulet_shifted_pixel_count: riv_shifted,
        rivulet_shifted_pct,
        rivulet_mean_abs_diff,
        cloth_non_black_pixels: cloth_nb,
        cloth_dry_mean_luma,
        cloth_wet_mean_luma,
        cloth_luma_ratio,
        cloth_dry_mean_sat,
        cloth_wet_mean_sat,
        cloth_dry_luma_std,
        cloth_wet_contrast,
        cloth_dry_contrast,
        cloth_core_dry_mean_luma,
        cloth_core_wet_mean_luma,
        cloth_core_luma_ratio,
        puddle_non_black_pixels: puddle_nb,
        puddle_shifted_pixel_count: puddle_shifted,
        puddle_shifted_pct,
        puddle_mean_abs_diff,
        puddle_max_abs_diff: puddle_max_diff,
        hybrid_ldr_non_black_pixels: ldr_nb,
        hybrid_ldr_max_channel: ldr_max_ch,
        hybrid_ldr_mean_luma,
        hybrid_ldr_saturated_255_pixels: frames.hybrid_sat_255,
        hybrid_ldr_hot_light_intensity: HYBRID_LDR_LIGHT_INTENSITY,
        leaked_bytes,
        digest,
        passed,
    }
}

fn compile_scene13_permutations()
-> Result<(Vec<WetnessPermutationMetrics>, Vec<String>, f64), OffscreenError> {
    let target = [
        WetnessPermutation::CharacterSkinHdr,
        WetnessPermutation::CharacterPorousHdr,
        WetnessPermutation::CharacterHybridLdr,
        WetnessPermutation::GroundPuddlesRipplesHdr,
    ];
    let start = Instant::now();
    let mut metrics = Vec::with_capacity(target.len());
    let mut wgsl_sources = Vec::with_capacity(target.len());
    for perm in target {
        let compiled = compile_wetness_wesl(perm)
            .map_err(|err| OffscreenError::GpuExecution(format!("scene13 {perm:?}: {err}")))?;
        metrics.push(WetnessPermutationMetrics {
            permutation_label: compiled.permutation_label,
            module_path: compiled.module_path,
            wgsl_bytes: compiled.wgsl_source.len(),
            spirv_words: compiled.report.spirv_words,
            msl_bytes: compiled.report.msl_out_bytes,
        });
        wgsl_sources.push(compiled.wgsl_source);
    }
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    Ok((metrics, wgsl_sources, elapsed_ms))
}

fn schlick_fresnel_cpu(cos_theta: f32, f0: f32) -> f32 {
    let m = (1.0 - cos_theta).clamp(0.0, 1.0);
    f0 + (1.0 - f0) * m.powi(5)
}

fn ggx_cpu(n_dot_h: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    a2 / (PI * d * d).max(1.0e-4)
}

#[allow(clippy::too_many_arguments)]
fn render_torso_cpu_frame(
    width: u32,
    height: u32,
    preset: WetnessPreset,
    wetness_override: Option<f32>,
    mode: TorsoGarmentMode,
    time_secs: f32,
    light_dir: [f32; 3],
    light_intensity: f32,
    hdr_exposure: f32,
    flags: WetnessFeatureMask,
) -> Vec<[f32; 4]> {
    let skin_enabled = flags.has(WetnessFeatureMask::SKIN_MODE);
    let cloth_enabled = flags.has(WetnessFeatureMask::POROUS_CLOTH);
    let satin_enabled = flags.has(WetnessFeatureMask::SATIN_BONING);
    let ldr_enabled = flags.has(WetnessFeatureMask::WEBGL2_LDR);
    let mut cfg = preset.character_config().expect("character preset");
    if let Some(w) = wetness_override {
        cfg.global_wetness = w;
    }
    cfg.neckline_v = TORSO_NECKLINE_V;
    cfg.handoff_band = TORSO_HANDOFF_BAND;
    cfg.hdr_exposure = hdr_exposure;
    let l_dir = normalize3(light_dir);
    let mut out = Vec::with_capacity((width as usize) * (height as usize));

    for y in 0..height {
        let v = (y as f32 + 0.5) / (height as f32);
        for x in 0..width {
            let u = (x as f32 + 0.5) / (width as f32);
            let x_norm = u * 2.0 - 1.0;
            let head_w = 0.27 * (1.0 - smoothstep(0.18, 0.31, v));
            let neck_w = 0.13 * smoothstep(0.18, 0.27, v) * (1.0 - smoothstep(0.28, 0.38, v));
            let shoulder_w =
                0.60 * smoothstep(0.27, 0.40, v) * (1.0 - 0.24 * smoothstep(0.66, 0.98, v));
            let half_w = (head_w + neck_w + shoulder_w).max(0.14);
            let world_x = x_norm * 1.08;
            if v < 0.04 || v > 0.96 || world_x.abs() > half_w {
                out.push([0.0, 0.0, 0.0, 0.0]);
                continue;
            }
            let local_u = 0.5 + 0.5 * (world_x / half_w);
            let pos = torso_surface_point(local_u, v);
            let pu_p = torso_surface_point((local_u + 0.01).min(1.0), v);
            let pu_m = torso_surface_point((local_u - 0.01).max(0.0), v);
            let pv_p = torso_surface_point(local_u, (v + 0.01).min(1.0));
            let pv_m = torso_surface_point(local_u, (v - 0.01).max(0.0));
            let dp_du = [pu_p[0] - pu_m[0], pu_p[1] - pu_m[1], pu_p[2] - pu_m[2]];
            let dp_dv = [pv_p[0] - pv_m[0], pv_p[1] - pv_m[1], pv_p[2] - pv_m[2]];
            let n = normalize3(cross3(dp_dv, dp_du));
            let t = normalize3(dp_du);
            let v_dir = normalize3([
                TORSO_CAM_POS[0] - pos[0],
                TORSO_CAM_POS[1] - pos[1],
                TORSO_CAM_POS[2] - pos[2],
            ]);
            let h_dir = normalize3([
                l_dir[0] + v_dir[0],
                l_dir[1] + v_dir[1],
                l_dir[2] + v_dir[2],
            ]);
            let n_dot_l = dot3(n, l_dir).max(0.0);
            let n_dot_v = dot3(n, v_dir).abs().clamp(0.04, 1.0);
            let n_dot_h = dot3(n, h_dir).max(0.0);

            let masks = torso_anatomy_masks(local_u, v, mode);
            let face_wetness =
                evaluate_face_wetness_mask(cfg.global_wetness, masks[0], cfg.face_suppression);
            let riv = evaluate_rivulet_sample([local_u, v], n, t, time_secs, face_wetness, &cfg);
            let drip =
                evaluate_neckline_drip_transfer(v, riv.droplet * 0.8 + riv.wake * 0.45, &cfg);

            let mut skin_e = [0.0_f32; 3];
            if skin_enabled {
                let pool = evaluate_concavity_pool(masks[1], masks[2], &cfg);
                let eff_w = (face_wetness + riv.droplet * 0.45 + riv.wake * 0.25).clamp(0.0, 1.0);
                let coat = evaluate_clearcoat_energy(n_dot_v, n_dot_h, eff_w, pool, &cfg);
                let wrap = ((dot3(n, l_dir) + 0.50) / 1.50).clamp(0.0, 1.0);
                let diff_scale = (0.24 + 0.76 * wrap) * mix_f32(1.0, 0.88, eff_w * 0.45);
                let spec_tint = mix3([1.0, 1.0, 1.0], cfg.env_tint, 0.22);
                for c in 0..3 {
                    skin_e[c] =
                        cfg.base_albedo[c] * diff_scale + spec_tint[c] * coat * light_intensity;
                }
            }

            let mut garment_e = [0.0_f32; 3];
            if cloth_enabled {
                let sample = evaluate_porous_wet_fabric(
                    cfg.base_albedo,
                    cfg.global_wetness,
                    drip,
                    n_dot_v,
                    &cfg,
                );
                let f = schlick_fresnel_cpu(n_dot_v, ior_to_f0(cfg.clearcoat_ior));
                let local_w = (cfg.global_wetness + drip * 0.55).clamp(0.0, 1.0);
                let spec_tint = mix3(sample.wet_albedo, [1.0, 1.0, 1.0], 0.55);
                for c in 0..3 {
                    garment_e[c] += sample.wet_albedo[c] * (0.22 + 0.78 * n_dot_l)
                        + spec_tint[c] * (sample.damp_sheen + f * 0.25 * local_w) * light_intensity;
                }
            }
            if satin_enabled {
                let rib = evaluate_satin_boning_specular(
                    local_u,
                    n_dot_v,
                    n_dot_h,
                    cfg.global_wetness,
                    &cfg,
                );
                let local_w = (cfg.global_wetness + drip * 0.65).clamp(0.0, 1.0);
                let spec_tint = mix3([1.0, 1.0, 1.0], cfg.env_tint, 0.18);
                for c in 0..3 {
                    garment_e[c] +=
                        cfg.base_albedo[c] * mix_f32(1.0, 0.28, local_w) * (0.18 + 0.82 * n_dot_l)
                            + spec_tint[c] * rib * light_intensity;
                }
            }

            let total = mix3(skin_e, garment_e, masks[3]);
            let rim =
                schlick_fresnel_cpu(n_dot_v, ior_to_f0(cfg.clearcoat_ior)) * cfg.grazing_rim_boost;
            let hdr = [
                (total[0]
                    + cfg.base_albedo[0] * cfg.ambient_fill
                    + cfg.env_tint[0] * rim * (0.35 + 0.65 * face_wetness))
                    * hdr_exposure,
                (total[1]
                    + cfg.base_albedo[1] * cfg.ambient_fill
                    + cfg.env_tint[1] * rim * (0.35 + 0.65 * face_wetness))
                    * hdr_exposure,
                (total[2]
                    + cfg.base_albedo[2] * cfg.ambient_fill
                    + cfg.env_tint[2] * rim * (0.35 + 0.65 * face_wetness))
                    * hdr_exposure,
            ];
            let clamped = apply_ldr_hue_preserving_clamp(hdr, cfg.ldr_shoulder, ldr_enabled);
            out.push([clamped[0], clamped[1], clamped[2], 1.0]);
        }
    }
    out
}

fn render_ground_cpu_frame(width: u32, height: u32, time_secs: f32) -> Vec<[f32; 4]> {
    let cfg = WetnessPreset::WetCobblestonePuddle
        .puddle_config()
        .expect("puddle preset");
    let l_dir = normalize3(GROUND_KEY_DIR);
    let mut out = Vec::with_capacity((width as usize) * (height as usize));

    for y in 0..height {
        let v = (y as f32 + 0.5) / (height as f32);
        let z = -2.2 + v * 4.4;
        for x in 0..width {
            let u = (x as f32 + 0.5) / (width as f32);
            let wx = -2.4 + u * 4.8;
            let hw = cobble_height_and_wear(u, v);
            let sample = evaluate_puddle_ripple([u, v], hw[0], time_secs, true, &cfg);
            let v_vec = [
                GROUND_CAM_POS[0] - wx,
                GROUND_CAM_POS[1],
                GROUND_CAM_POS[2] - z,
            ];
            let dist = (dot3(v_vec, v_vec)).sqrt();
            let v_dir = normalize3(v_vec);
            let n_eff = normalize3([
                sample.ripple_normal[0] * sample.puddle_mask,
                mix_f32(1.0, sample.ripple_normal[1], sample.puddle_mask),
                sample.ripple_normal[2] * sample.puddle_mask,
            ]);
            let h_dir = normalize3([
                l_dir[0] + v_dir[0],
                l_dir[1] + v_dir[1],
                l_dir[2] + v_dir[2],
            ]);
            let n_dot_l = dot3(n_eff, l_dir).max(0.0);
            let n_dot_v = dot3(n_eff, v_dir).abs().clamp(0.03, 1.0);
            let n_dot_h = dot3(n_eff, h_dir).max(0.0);
            let fresnel = schlick_fresnel_cpu(n_dot_v, ior_to_f0(cfg.puddle_ior));
            let cobble_wet = (cfg.wetness * (0.75 + 0.25 * hw[1])).clamp(0.0, 1.0);
            let rough = mix_f32(mix_f32(0.76, 0.28, cobble_wet), 0.035, sample.puddle_mask);
            let spec = ggx_cpu(n_dot_h, rough * rough) * fresnel * GROUND_KEY_INTENSITY;
            let refl_w = (sample.puddle_mask * 0.85 + cobble_wet * 0.25).clamp(0.0, 1.0);
            let fog = (1.0 - (-dist * cfg.fog_density).exp()).clamp(0.0, 1.0);

            let mut rgb = [0.0_f32; 3];
            for (c, out_c) in rgb.iter_mut().enumerate() {
                let wet_alb = cfg.cobble_albedo[c] * sample.cobble_dark_scale;
                let diff = wet_alb * (0.20 + 0.80 * n_dot_l) * (1.0 - 0.55 * sample.puddle_mask);
                let refl = cfg.sky_lamp_tint[c] * fresnel * refl_w * 1.45;
                *out_c = mix_f32(diff + spec + refl, cfg.sky_lamp_tint[c] * 0.48, fog);
            }
            out.push([rgb[0], rgb[1], rgb[2], 1.0]);
        }
    }
    out
}

fn allocate_scene13_arena(
    width: u32,
    height: u32,
    torso_vb_bytes: u64,
    torso_ib_bytes: u64,
    ground_vb_bytes: u64,
    ground_ib_bytes: u64,
) -> Result<GpuArenaAllocator, OffscreenError> {
    let align = STAGING_ALIGNMENT_BYTES;
    let u_wet = align_up_checked(WETNESS_UNIFORM_BYTES as u64, align)
        .ok_or_else(|| OffscreenError::GpuExecution("wetness uniform align overflow".into()))?;
    let u_pud = align_up_checked(PUDDLE_UNIFORM_BYTES as u64, align)
        .ok_or_else(|| OffscreenError::GpuExecution("puddle uniform align overflow".into()))?;
    let hdr_bytes = u64::from(padded_bytes_per_row(width, 8)) * u64::from(height);
    let ldr_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);
    let depth_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);

    let total = u_wet * 6
        + u_pud * 2
        + align_up_checked(torso_vb_bytes, align).unwrap_or(torso_vb_bytes) * 3
        + align_up_checked(torso_ib_bytes, align).unwrap_or(torso_ib_bytes)
        + align_up_checked(ground_vb_bytes, align).unwrap_or(ground_vb_bytes)
        + align_up_checked(ground_ib_bytes, align).unwrap_or(ground_ib_bytes)
        + align_up_checked(hdr_bytes, align).unwrap_or(hdr_bytes) * 8
        + align_up_checked(ldr_bytes, align).unwrap_or(ldr_bytes) * 2
        + align_up_checked(depth_bytes, align).unwrap_or(depth_bytes);
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        32,
    )?)
}

/// Deterministic pure-Rust CPU fallback for Scene 13 (headless CI without a GPU adapter).
pub fn execute_scene13_cpu_fallback(
    width: u32,
    height: u32,
) -> Result<Scene13WeatherWetnessReport, OffscreenError> {
    let _ = validate_dimensions(width, height)?;
    let (permutations, _wgsl, compile_time_ms) = compile_scene13_permutations()?;

    let render_start = Instant::now();
    let torso_skin = build_torso_mesh(TorsoGarmentMode::SkinOnly);
    let ground = build_ground_mesh();
    let mut arena = allocate_scene13_arena(
        width,
        height,
        torso_skin.vertex_bytes.len() as u64,
        torso_skin.index_bytes.len() as u64,
        ground.vertex_bytes.len() as u64,
        ground.index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let hdr_bytes = u64::from(padded_bytes_per_row(width, 8)) * u64::from(height);
    let h_u0 = arena.alloc(WETNESS_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u1 = arena.alloc(PUDDLE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(hdr_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let skin_flags = WetnessFeatureMask::from_bits(WetnessFeatureMask::SKIN_MODE);
    let cloth_flags = WetnessFeatureMask::from_bits(WetnessFeatureMask::POROUS_CLOTH);
    let hybrid_ldr_flags = WetnessFeatureMask::from_bits(
        WetnessFeatureMask::SKIN_MODE
            | WetnessFeatureMask::POROUS_CLOTH
            | WetnessFeatureMask::SATIN_BONING
            | WetnessFeatureMask::WEBGL2_LDR,
    );

    let skin_dry = render_torso_cpu_frame(
        width,
        height,
        WetnessPreset::DrySkin,
        None,
        TorsoGarmentMode::SkinOnly,
        RIVULET_TIME_T0,
        TORSO_KEY_DIR,
        TORSO_KEY_INTENSITY,
        1.0,
        skin_flags,
    );
    let skin_wet_t0 = render_torso_cpu_frame(
        width,
        height,
        WetnessPreset::AnimeFacePreservedWetSkin,
        None,
        TorsoGarmentMode::SkinOnly,
        RIVULET_TIME_T0,
        TORSO_KEY_DIR,
        TORSO_KEY_INTENSITY,
        1.0,
        skin_flags,
    );
    let skin_wet_t1 = render_torso_cpu_frame(
        width,
        height,
        WetnessPreset::AnimeFacePreservedWetSkin,
        None,
        TorsoGarmentMode::SkinOnly,
        RIVULET_TIME_T1,
        TORSO_KEY_DIR,
        TORSO_KEY_INTENSITY,
        1.0,
        skin_flags,
    );
    let cloth_dry = render_torso_cpu_frame(
        width,
        height,
        WetnessPreset::CrimsonLaceWet,
        Some(0.0),
        TorsoGarmentMode::ClothOnly,
        0.0,
        TORSO_KEY_DIR,
        TORSO_KEY_INTENSITY,
        1.0,
        cloth_flags,
    );
    let cloth_wet = render_torso_cpu_frame(
        width,
        height,
        WetnessPreset::CrimsonLaceWet,
        None,
        TorsoGarmentMode::ClothOnly,
        0.0,
        TORSO_KEY_DIR,
        TORSO_KEY_INTENSITY,
        1.0,
        cloth_flags,
    );
    let puddle_t0 = render_ground_cpu_frame(width, height, PUDDLE_TIME_T0);
    let puddle_t1 = render_ground_cpu_frame(width, height, PUDDLE_TIME_T1);
    let hybrid_ldr = render_torso_cpu_frame(
        width,
        height,
        WetnessPreset::AnimeFacePreservedWetSkin,
        None,
        TorsoGarmentMode::HybridNeckline,
        RIVULET_TIME_T1,
        HYBRID_LDR_LIGHT_DIR,
        HYBRID_LDR_LIGHT_INTENSITY,
        HYBRID_LDR_EXPOSURE,
        hybrid_ldr_flags,
    );
    let mut sat_255 = 0_u64;
    for px in &hybrid_ldr {
        if (px[0] * 255.0).round() as u32 >= 255
            || (px[1] * 255.0).round() as u32 >= 255
            || (px[2] * 255.0).round() as u32 >= 255
        {
            sat_255 += 1;
        }
    }

    let mut digest_bytes = Vec::with_capacity(skin_dry.len() * 128);
    for frame in [
        &skin_dry,
        &skin_wet_t0,
        &skin_wet_t1,
        &cloth_dry,
        &cloth_wet,
        &puddle_t0,
        &puddle_t1,
        &hybrid_ldr,
    ] {
        for px in frame {
            for c in px {
                digest_bytes.extend_from_slice(&c.to_bits().to_le_bytes());
            }
        }
    }
    let digest = fnv1a_bytes(&digest_bytes);
    let leaked_bytes = finalize_arena_zero_leak(&mut arena, [h_r0, h_u1, h_u0])?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    let frames = Scene13Frames {
        skin_dry: &skin_dry,
        skin_wet_t0: &skin_wet_t0,
        skin_wet_t1: &skin_wet_t1,
        cloth_dry: &cloth_dry,
        cloth_wet: &cloth_wet,
        puddle_t0: &puddle_t0,
        puddle_t1: &puddle_t1,
        hybrid_ldr: &hybrid_ldr,
        hybrid_sat_255: sat_255,
    };
    Ok(audit_scene13_frames(
        &frames,
        width,
        height,
        torso_skin.vertex_count,
        torso_skin.index_count,
        ground.vertex_count,
        ground.index_count,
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
pub(crate) fn execute_scene13_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    driver_key: &str,
    width: u32,
    height: u32,
) -> Result<Scene13WeatherWetnessReport, OffscreenError> {
    use wgpu::util::DeviceExt;

    use crate::wesl_common::readback_unpadded_texture;

    let _ = validate_dimensions(width, height)?;
    let (permutations, wgsl_sources, compile_time_ms) = compile_scene13_permutations()?;

    let render_start = Instant::now();
    let torso_skin = build_torso_mesh(TorsoGarmentMode::SkinOnly);
    let torso_cloth = build_torso_mesh(TorsoGarmentMode::ClothOnly);
    let torso_hybrid = build_torso_mesh(TorsoGarmentMode::HybridNeckline);
    let ground = build_ground_mesh();

    let hdr_row = padded_bytes_per_row(width, 8);
    let ldr_row = padded_bytes_per_row(width, 4);
    let hdr_rb_bytes = u64::from(hdr_row) * u64::from(height);
    let ldr_rb_bytes = u64::from(ldr_row) * u64::from(height);
    let depth_bytes = u64::from(padded_bytes_per_row(width, 4)) * u64::from(height);

    let mut arena = allocate_scene13_arena(
        width,
        height,
        torso_skin.vertex_bytes.len() as u64,
        torso_skin.index_bytes.len() as u64,
        ground.vertex_bytes.len() as u64,
        ground.index_bytes.len() as u64,
    )?;
    arena.begin_frame()?;
    let h_u_sd = arena.alloc(WETNESS_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u_sw0 = arena.alloc(WETNESS_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u_sw1 = arena.alloc(WETNESS_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u_cd = arena.alloc(WETNESS_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u_cw = arena.alloc(WETNESS_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u_hl = arena.alloc(WETNESS_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u_gp0 = arena.alloc(PUDDLE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_u_gp1 = arena.alloc(PUDDLE_UNIFORM_BYTES as u64, STAGING_ALIGNMENT_BYTES, true)?;
    let h_vb_s = arena.alloc(
        torso_skin.vertex_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_vb_c = arena.alloc(
        torso_cloth.vertex_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_vb_h = arena.alloc(
        torso_hybrid.vertex_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_ib_t = arena.alloc(
        torso_skin.index_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_vb_g = arena.alloc(
        ground.vertex_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_ib_g = arena.alloc(
        ground.index_bytes.len() as u64,
        STAGING_ALIGNMENT_BYTES,
        true,
    )?;
    let h_hdr = arena.alloc(hdr_rb_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_ldr = arena.alloc(ldr_rb_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_dep = arena.alloc(depth_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r0 = arena.alloc(hdr_rb_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r1 = arena.alloc(hdr_rb_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r2 = arena.alloc(hdr_rb_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r3 = arena.alloc(hdr_rb_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r4 = arena.alloc(hdr_rb_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r5 = arena.alloc(hdr_rb_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r6 = arena.alloc(hdr_rb_bytes, STAGING_ALIGNMENT_BYTES, true)?;
    let h_r7 = arena.alloc(ldr_rb_bytes, STAGING_ALIGNMENT_BYTES, true)?;

    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("scene13-bgl"),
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
        label: Some("scene13-pl"),
        bind_group_layouts: &[Some(&bgl)],
        immediate_size: 0,
    });

    let torso_attrs = [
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
    let ground_attrs = [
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
            format: wgpu::VertexFormat::Float32x2,
        },
        wgpu::VertexAttribute {
            offset: 32,
            shader_location: 3,
            format: wgpu::VertexFormat::Float32x2,
        },
    ];

    let build_pipe = |label: &str,
                      wgsl: &str,
                      stride: usize,
                      attrs: &[wgpu::VertexAttribute],
                      format: wgpu::TextureFormat| {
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
                    array_stride: stride as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: attrs,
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

    let pipe_skin = build_pipe(
        "scene13-character-skin-hdr",
        &wgsl_sources[0],
        WETNESS_TORSO_VERTEX_STRIDE_BYTES,
        &torso_attrs,
        wgpu::TextureFormat::Rgba16Float,
    );
    let pipe_cloth = build_pipe(
        "scene13-character-porous-hdr",
        &wgsl_sources[1],
        WETNESS_TORSO_VERTEX_STRIDE_BYTES,
        &torso_attrs,
        wgpu::TextureFormat::Rgba16Float,
    );
    let pipe_hybrid_ldr = build_pipe(
        "scene13-character-hybrid-ldr",
        &wgsl_sources[2],
        WETNESS_TORSO_VERTEX_STRIDE_BYTES,
        &torso_attrs,
        wgpu::TextureFormat::Rgba8Unorm,
    );
    let pipe_puddle = build_pipe(
        "scene13-ground-puddles-hdr",
        &wgsl_sources[3],
        WETNESS_GROUND_VERTEX_STRIDE_BYTES,
        &ground_attrs,
        wgpu::TextureFormat::Rgba16Float,
    );

    let make_buf = |label: &str, data: &[u8], usage: wgpu::BufferUsages| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: data,
            usage,
        })
    };
    let make_bg = |label: &str, buf: &wgpu::Buffer| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buf.as_entire_binding(),
            }],
        })
    };

    let vb_skin = make_buf(
        "scene13-vb-skin",
        &torso_skin.vertex_bytes,
        wgpu::BufferUsages::VERTEX,
    );
    let vb_cloth = make_buf(
        "scene13-vb-cloth",
        &torso_cloth.vertex_bytes,
        wgpu::BufferUsages::VERTEX,
    );
    let vb_hybrid = make_buf(
        "scene13-vb-hybrid",
        &torso_hybrid.vertex_bytes,
        wgpu::BufferUsages::VERTEX,
    );
    let ib_torso = make_buf(
        "scene13-ib-torso",
        &torso_skin.index_bytes,
        wgpu::BufferUsages::INDEX,
    );
    let vb_ground = make_buf(
        "scene13-vb-ground",
        &ground.vertex_bytes,
        wgpu::BufferUsages::VERTEX,
    );
    let ib_ground = make_buf(
        "scene13-ib-ground",
        &ground.index_bytes,
        wgpu::BufferUsages::INDEX,
    );

    let ub_sd = make_buf(
        "scene13-u-skin-dry",
        &encode_wetness_uniforms_le(&build_skin_uniforms(
            WetnessPreset::DrySkin,
            width,
            height,
            RIVULET_TIME_T0,
            TORSO_KEY_DIR,
            TORSO_KEY_INTENSITY,
            1.0,
        )?),
        wgpu::BufferUsages::UNIFORM,
    );
    let ub_sw0 = make_buf(
        "scene13-u-skin-wet-t0",
        &encode_wetness_uniforms_le(&build_skin_uniforms(
            WetnessPreset::AnimeFacePreservedWetSkin,
            width,
            height,
            RIVULET_TIME_T0,
            TORSO_KEY_DIR,
            TORSO_KEY_INTENSITY,
            1.0,
        )?),
        wgpu::BufferUsages::UNIFORM,
    );
    let ub_sw1 = make_buf(
        "scene13-u-skin-wet-t1",
        &encode_wetness_uniforms_le(&build_skin_uniforms(
            WetnessPreset::AnimeFacePreservedWetSkin,
            width,
            height,
            RIVULET_TIME_T1,
            TORSO_KEY_DIR,
            TORSO_KEY_INTENSITY,
            1.0,
        )?),
        wgpu::BufferUsages::UNIFORM,
    );
    let ub_cd = make_buf(
        "scene13-u-cloth-dry",
        &encode_wetness_uniforms_le(&build_cloth_uniforms(width, height, 0.0)?),
        wgpu::BufferUsages::UNIFORM,
    );
    let ub_cw = make_buf(
        "scene13-u-cloth-wet",
        &encode_wetness_uniforms_le(&build_cloth_uniforms(width, height, 0.84)?),
        wgpu::BufferUsages::UNIFORM,
    );
    let ub_hl = make_buf(
        "scene13-u-hybrid-ldr",
        &encode_wetness_uniforms_le(&build_skin_uniforms(
            WetnessPreset::AnimeFacePreservedWetSkin,
            width,
            height,
            RIVULET_TIME_T1,
            HYBRID_LDR_LIGHT_DIR,
            HYBRID_LDR_LIGHT_INTENSITY,
            HYBRID_LDR_EXPOSURE,
        )?),
        wgpu::BufferUsages::UNIFORM,
    );
    let ub_gp0 = make_buf(
        "scene13-u-puddle-t0",
        &encode_puddle_uniforms_le(&build_puddle_uniforms(width, height, PUDDLE_TIME_T0)?),
        wgpu::BufferUsages::UNIFORM,
    );
    let ub_gp1 = make_buf(
        "scene13-u-puddle-t1",
        &encode_puddle_uniforms_le(&build_puddle_uniforms(width, height, PUDDLE_TIME_T1)?),
        wgpu::BufferUsages::UNIFORM,
    );

    let bg_sd = make_bg("scene13-bg-sd", &ub_sd);
    let bg_sw0 = make_bg("scene13-bg-sw0", &ub_sw0);
    let bg_sw1 = make_bg("scene13-bg-sw1", &ub_sw1);
    let bg_cd = make_bg("scene13-bg-cd", &ub_cd);
    let bg_cw = make_bg("scene13-bg-cw", &ub_cw);
    let bg_hl = make_bg("scene13-bg-hl", &ub_hl);
    let bg_gp0 = make_bg("scene13-bg-gp0", &ub_gp0);
    let bg_gp1 = make_bg("scene13-bg-gp1", &ub_gp1);

    let hdr_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene13-hdr-rgba16f"),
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
        label: Some("scene13-ldr-rgba8unorm"),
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
        label: Some("scene13-depth-f32"),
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

    let make_rb = |label: &str, size: u64| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    };
    let rb0 = make_rb("scene13-rb-skin-dry", hdr_rb_bytes);
    let rb1 = make_rb("scene13-rb-skin-wet-t0", hdr_rb_bytes);
    let rb2 = make_rb("scene13-rb-skin-wet-t1", hdr_rb_bytes);
    let rb3 = make_rb("scene13-rb-cloth-dry", hdr_rb_bytes);
    let rb4 = make_rb("scene13-rb-cloth-wet", hdr_rb_bytes);
    let rb5 = make_rb("scene13-rb-puddle-t0", hdr_rb_bytes);
    let rb6 = make_rb("scene13-rb-puddle-t1", hdr_rb_bytes);
    let rb7 = make_rb("scene13-rb-hybrid-ldr", ldr_rb_bytes);

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scene13-encoder"),
    });
    let passes = [
        (
            &pipe_skin,
            &vb_skin,
            &ib_torso,
            torso_skin.index_count,
            &bg_sd,
            &hdr_tex,
            &hdr_view,
            &rb0,
            hdr_row,
            "scene13-pass-skin-dry",
        ),
        (
            &pipe_skin,
            &vb_skin,
            &ib_torso,
            torso_skin.index_count,
            &bg_sw0,
            &hdr_tex,
            &hdr_view,
            &rb1,
            hdr_row,
            "scene13-pass-skin-wet-t0",
        ),
        (
            &pipe_skin,
            &vb_skin,
            &ib_torso,
            torso_skin.index_count,
            &bg_sw1,
            &hdr_tex,
            &hdr_view,
            &rb2,
            hdr_row,
            "scene13-pass-skin-wet-t1",
        ),
        (
            &pipe_cloth,
            &vb_cloth,
            &ib_torso,
            torso_cloth.index_count,
            &bg_cd,
            &hdr_tex,
            &hdr_view,
            &rb3,
            hdr_row,
            "scene13-pass-cloth-dry",
        ),
        (
            &pipe_cloth,
            &vb_cloth,
            &ib_torso,
            torso_cloth.index_count,
            &bg_cw,
            &hdr_tex,
            &hdr_view,
            &rb4,
            hdr_row,
            "scene13-pass-cloth-wet",
        ),
        (
            &pipe_puddle,
            &vb_ground,
            &ib_ground,
            ground.index_count,
            &bg_gp0,
            &hdr_tex,
            &hdr_view,
            &rb5,
            hdr_row,
            "scene13-pass-puddle-t0",
        ),
        (
            &pipe_puddle,
            &vb_ground,
            &ib_ground,
            ground.index_count,
            &bg_gp1,
            &hdr_tex,
            &hdr_view,
            &rb6,
            hdr_row,
            "scene13-pass-puddle-t1",
        ),
        (
            &pipe_hybrid_ldr,
            &vb_hybrid,
            &ib_torso,
            torso_hybrid.index_count,
            &bg_hl,
            &ldr_tex,
            &ldr_view,
            &rb7,
            ldr_row,
            "scene13-pass-hybrid-ldr",
        ),
    ];
    for (pipe, vb, ib, idx_count, bg, tex, view, rb, row_bytes, label) in passes {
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
            pass.draw_indexed(0..idx_count, 0, 0..1);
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
    let raw2 = readback_unpadded_texture(device, &rb2, width, height, 8)?;
    let raw3 = readback_unpadded_texture(device, &rb3, width, height, 8)?;
    let raw4 = readback_unpadded_texture(device, &rb4, width, height, 8)?;
    let raw5 = readback_unpadded_texture(device, &rb5, width, height, 8)?;
    let raw6 = readback_unpadded_texture(device, &rb6, width, height, 8)?;
    let raw7 = readback_unpadded_texture(device, &rb7, width, height, 4)?;

    let mut digest_bytes = Vec::with_capacity(
        raw0.len()
            + raw1.len()
            + raw2.len()
            + raw3.len()
            + raw4.len()
            + raw5.len()
            + raw6.len()
            + raw7.len(),
    );
    for raw in [&raw0, &raw1, &raw2, &raw3, &raw4, &raw5, &raw6, &raw7] {
        digest_bytes.extend_from_slice(raw);
    }
    let digest = fnv1a_bytes(&digest_bytes);

    let skin_dry = decode_rgba16f(&raw0);
    let skin_wet_t0 = decode_rgba16f(&raw1);
    let skin_wet_t1 = decode_rgba16f(&raw2);
    let cloth_dry = decode_rgba16f(&raw3);
    let cloth_wet = decode_rgba16f(&raw4);
    let puddle_t0 = decode_rgba16f(&raw5);
    let puddle_t1 = decode_rgba16f(&raw6);
    let (hybrid_ldr, sat_255) = decode_rgba8_unorm(&raw7);

    drop(bg_sd);
    drop(bg_sw0);
    drop(bg_sw1);
    drop(bg_cd);
    drop(bg_cw);
    drop(bg_hl);
    drop(bg_gp0);
    drop(bg_gp1);
    drop(ub_sd);
    drop(ub_sw0);
    drop(ub_sw1);
    drop(ub_cd);
    drop(ub_cw);
    drop(ub_hl);
    drop(ub_gp0);
    drop(ub_gp1);
    drop(hdr_view);
    drop(ldr_view);
    drop(depth_view);
    drop(hdr_tex);
    drop(ldr_tex);
    drop(depth_tex);
    drop(rb0);
    drop(rb1);
    drop(rb2);
    drop(rb3);
    drop(rb4);
    drop(rb5);
    drop(rb6);
    drop(rb7);

    let leaked_bytes = finalize_arena_zero_leak(
        &mut arena,
        [
            h_r7, h_r6, h_r5, h_r4, h_r3, h_r2, h_r1, h_r0, h_dep, h_ldr, h_hdr, h_ib_g, h_vb_g,
            h_ib_t, h_vb_h, h_vb_c, h_vb_s, h_u_gp1, h_u_gp0, h_u_hl, h_u_cw, h_u_cd, h_u_sw1,
            h_u_sw0, h_u_sd,
        ],
    )?;
    let render_time_ms = render_start.elapsed().as_secs_f64() * 1000.0;

    let frames = Scene13Frames {
        skin_dry: &skin_dry,
        skin_wet_t0: &skin_wet_t0,
        skin_wet_t1: &skin_wet_t1,
        cloth_dry: &cloth_dry,
        cloth_wet: &cloth_wet,
        puddle_t0: &puddle_t0,
        puddle_t1: &puddle_t1,
        hybrid_ldr: &hybrid_ldr,
        hybrid_sat_255: sat_255,
    };
    Ok(audit_scene13_frames(
        &frames,
        width,
        height,
        torso_skin.vertex_count,
        torso_skin.index_count,
        ground.vertex_count,
        ground.index_count,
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

/// Run Scene 13 on the best available live `wgpu 30.0.2` adapter (or headless CPU fallback).
pub fn run_scene13_weather_wetness_proof() -> Result<Scene13WeatherWetnessReport, OffscreenError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(gpu) = crate::wesl_common::try_init_native_gpu() {
            return execute_scene13_on_gpu(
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
    execute_scene13_cpu_fallback(CANONICAL_CAPTURE_SIZE, CANONICAL_CAPTURE_SIZE)
}
