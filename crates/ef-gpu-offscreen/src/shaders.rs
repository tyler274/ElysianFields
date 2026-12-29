//! Self-contained WGSL compute shaders and matching pure-Rust CPU reference evaluators
//! for the four canonical offscreen optical capture scenes.

use ef_diff_render::{CanonicalDiffScene, RgbaFrame};

/// Compute workgroup X/Y dimension used by all canonical offscreen shaders.
pub const WORKGROUP_SIZE: u32 = 8;

/// Uniform parameter block size in bytes (`[width, height, scene_id, reserved]`).
pub const UNIFORM_BUFFER_SIZE_BYTES: u64 = 16;

/// Entry point name shared across all canonical offscreen compute shaders.
pub const SHADER_ENTRY_POINT: &str = "main";

/// WGSL compute shader for `CardFoilTabletop`: recessed card frame and iridescent Fresnel foil.
pub const SHADER_CARD_FOIL_TABLETOP: &str = r#"
struct CaptureParams {
    width: u32,
    height: u32,
    scene_id: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> params: CaptureParams;
@group(0) @binding(1) var<storage, read_write> out_pixels: array<u32>;

fn clamp01(x: f32) -> f32 {
    return clamp(x, 0.0, 1.0);
}

fn sstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = max(edge1 - edge0, 1e-6);
    let t = clamp01((x - edge0) / denom);
    return t * t * (3.0 - 2.0 * t);
}

fn sd_round_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = abs(px) - bx + r;
    let qy = abs(py) - by + r;
    let ox = max(qx, 0.0);
    let oy = max(qy, 0.0);
    return sqrt(ox * ox + oy * oy) + min(max(qx, qy), 0.0) - r;
}

fn pack_rgba8(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let ru = u32(floor(clamp01(r) * 255.0 + 0.5));
    let gu = u32(floor(clamp01(g) * 255.0 + 0.5));
    let bu = u32(floor(clamp01(b) * 255.0 + 0.5));
    let au = u32(floor(clamp01(a) * 255.0 + 0.5));
    return ru | (gu << 8u) | (bu << 16u) | (au << 24u);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }

    let w = f32(params.width);
    let h = f32(params.height);
    let uvx = (f32(gid.x) + 0.5) / w;
    let uvy = (f32(gid.y) + 0.5) / h;
    let px = uvx - 0.5;
    let py = uvy - 0.5;
    let fw = 1.5 / min(w, h);

    // Dark matte tabletop with wood grain ripple and soft overhead spotlight.
    let dist_center = sqrt(px * px + py * py);
    let spot = exp(-dist_center * dist_center * 3.8);
    let grain = 0.5 + 0.5 * sin(uvy * 68.0 + sin(uvx * 11.0) * 1.6);
    let table_r = (0.08 + 0.04 * grain) * (0.35 + 0.85 * spot);
    let table_g = (0.06 + 0.025 * grain) * (0.35 + 0.85 * spot);
    let table_b = (0.055 + 0.02 * grain) * (0.35 + 0.85 * spot);

    let sd_outer = sd_round_box(px, py, 0.28, 0.39, 0.032);
    let sd_inner = sd_round_box(px, py, 0.235, 0.345, 0.018);

    let shadow = 1.0 - 0.55 * exp(-max(sd_outer, 0.0) * 18.0);
    var col_r = table_r * shadow;
    var col_g = table_g * shadow;
    var col_b = table_b * shadow;

    // Outer recessed gold bezel frame.
    let bezel_mask = 1.0 - sstep(-fw, fw, sd_outer);
    let bevel_t = clamp01(1.0 + sd_outer * 30.0);
    let bevel_lit = 0.55 + 0.45 * clamp01((-px - py) * 2.2 + 0.5);
    let frame_r = mix(0.68, 0.32, bevel_t) * bevel_lit;
    let frame_g = mix(0.54, 0.25, bevel_t) * bevel_lit;
    let frame_b = mix(0.24, 0.14, bevel_t) * bevel_lit;

    col_r = mix(col_r, frame_r, bezel_mask);
    col_g = mix(col_g, frame_g, bezel_mask);
    col_b = mix(col_b, frame_b, bezel_mask);

    // Inner holographic Fresnel foil window.
    let inner_mask = 1.0 - sstep(-fw, fw, sd_inner);
    let nx = px * 1.15;
    let ny = -py * 0.85;
    let nlen = sqrt(nx * nx + ny * ny + 1.0);
    let ndotv = clamp01(1.0 / nlen);
    let fresnel = 0.12 + 0.88 * pow(max(1.0 - ndotv, 0.0), 3.2);
    let phase = 6.2831853 * (0.95 * (px + py) + 0.45 * (1.0 - ndotv) + 0.09 * sin(px * 22.0 - py * 14.0));
    let iri_r = 0.5 + 0.5 * cos(phase);
    let iri_g = 0.5 + 0.5 * cos(phase + 2.0943951);
    let iri_b = 0.5 + 0.5 * cos(phase + 4.1887902);
    let glint = exp(-pow((px + py * 0.72 + 0.06) / 0.09, 2.0)) * 0.55;

    let base_r = 0.09 + 0.12 * (0.5 - py);
    let base_g = 0.11 + 0.14 * (0.5 - py);
    let base_b = 0.22 + 0.18 * (0.5 - py);
    let recess = 0.72 + 0.28 * clamp01(-sd_inner * 24.0);

    let foil_r = (mix(base_r, iri_r, 0.72 * fresnel) + glint * 0.9) * recess;
    let foil_g = (mix(base_g, iri_g, 0.72 * fresnel) + glint * 0.95) * recess;
    let foil_b = (mix(base_b, iri_b, 0.72 * fresnel) + glint * 1.0) * recess;

    col_r = mix(col_r, foil_r, inner_mask);
    col_g = mix(col_g, foil_g, inner_mask);
    col_b = mix(col_b, foil_b, inner_mask);

    let idx = gid.y * params.width + gid.x;
    out_pixels[idx] = pack_rgba8(col_r, col_g, col_b, 1.0);
}
"#;

/// WGSL compute shader for `HosierySheerGradient`: strain-coupled Beer-Lambert transmittance.
pub const SHADER_HOSIERY_SHEER_GRADIENT: &str = r#"
struct CaptureParams {
    width: u32,
    height: u32,
    scene_id: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> params: CaptureParams;
@group(0) @binding(1) var<storage, read_write> out_pixels: array<u32>;

fn clamp01(x: f32) -> f32 {
    return clamp(x, 0.0, 1.0);
}

fn sstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = max(edge1 - edge0, 1e-6);
    let t = clamp01((x - edge0) / denom);
    return t * t * (3.0 - 2.0 * t);
}

fn pack_rgba8(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let ru = u32(floor(clamp01(r) * 255.0 + 0.5));
    let gu = u32(floor(clamp01(g) * 255.0 + 0.5));
    let bu = u32(floor(clamp01(b) * 255.0 + 0.5));
    let au = u32(floor(clamp01(a) * 255.0 + 0.5));
    return ru | (gu << 8u) | (bu << 16u) | (au << 24u);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }

    let w = f32(params.width);
    let h = f32(params.height);
    let uvx = (f32(gid.x) + 0.5) / w;
    let uvy = (f32(gid.y) + 0.5) / h;
    let fw = 1.5 / min(w, h);

    // Cool studio sweep background.
    let bg_r = mix(0.05, 0.11, 1.0 - uvy);
    let bg_g = mix(0.055, 0.125, 1.0 - uvy);
    let bg_b = mix(0.08, 0.17, 1.0 - uvy);

    let radius = 0.27 - 0.055 * uvy + 0.025 * sin(uvy * 3.1415926);
    let dx = uvx - 0.5;
    let edge_dist = abs(dx) - radius;
    let coverage = 1.0 - sstep(-fw, fw, edge_dist);

    let x_norm = clamp(dx / max(radius, 1e-4), -0.999, 0.999);
    let nz = sqrt(max(1.0 - x_norm * x_norm, 0.0));
    let ndotv = max(nz, 0.08);

    // Key + fill lighting across cylindrical limb normal.
    let ndotl = clamp01(x_norm * 0.52 - 0.18 * (uvy - 0.5) + nz * 0.84);
    let diff = 0.26 + 0.74 * ndotl;

    // Strain peaks along the calf curve, thinning optical depth via Beer-Lambert law.
    let strain_v = (uvy - 0.58) / 0.28;
    let strain = 0.18 + 0.34 * exp(-strain_v * strain_v) * (1.0 - 0.35 * x_norm * x_norm);
    let base_density = 0.48;
    let optical_depth = (base_density * (1.0 - 0.55 * strain)) / max(ndotv, 0.12);
    let transmittance = exp(-optical_depth);

    let skin_r = 0.78 * diff;
    let skin_g = 0.54 * diff;
    let skin_b = 0.42 * diff;

    let silk_r = 0.055 * (0.45 + 0.55 * ndotl);
    let silk_g = 0.042 * (0.45 + 0.55 * ndotl);
    let silk_b = 0.058 * (0.45 + 0.55 * ndotl);

    let sheen = pow(max(1.0 - nz, 0.0), 3.0) * 0.42;
    let limb_r = skin_r * transmittance + silk_r * (1.0 - transmittance) + sheen * 0.62;
    let limb_g = skin_g * transmittance + silk_g * (1.0 - transmittance) + sheen * 0.56;
    let limb_b = skin_b * transmittance + silk_b * (1.0 - transmittance) + sheen * 0.68;

    let col_r = mix(bg_r, limb_r, coverage);
    let col_g = mix(bg_g, limb_g, coverage);
    let col_b = mix(bg_b, limb_b, coverage);

    let idx = gid.y * params.width + gid.x;
    out_pixels[idx] = pack_rgba8(col_r, col_g, col_b, 1.0);
}
"#;

/// WGSL compute shader for `FishnetMoireStress`: band-limited diamond SDF anti-aliased against pixel footprint.
pub const SHADER_FISHNET_MOIRE_STRESS: &str = r#"
struct CaptureParams {
    width: u32,
    height: u32,
    scene_id: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> params: CaptureParams;
@group(0) @binding(1) var<storage, read_write> out_pixels: array<u32>;

fn clamp01(x: f32) -> f32 {
    return clamp(x, 0.0, 1.0);
}

fn sstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = max(edge1 - edge0, 1e-6);
    let t = clamp01((x - edge0) / denom);
    return t * t * (3.0 - 2.0 * t);
}

fn pack_rgba8(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let ru = u32(floor(clamp01(r) * 255.0 + 0.5));
    let gu = u32(floor(clamp01(g) * 255.0 + 0.5));
    let bu = u32(floor(clamp01(b) * 255.0 + 0.5));
    let au = u32(floor(clamp01(a) * 255.0 + 0.5));
    return ru | (gu << 8u) | (bu << 16u) | (au << 24u);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }

    let w = f32(params.width);
    let h = f32(params.height);
    let uvx = (f32(gid.x) + 0.5) / w;
    let uvy = (f32(gid.y) + 0.5) / h;
    let fw = 1.5 / min(w, h);

    let bg_r = mix(0.08, 0.14, 1.0 - uvy);
    let bg_g = mix(0.085, 0.145, 1.0 - uvy);
    let bg_b = mix(0.10, 0.165, 1.0 - uvy);

    let radius = 0.34 - 0.04 * uvy;
    let dx = uvx - 0.5;
    let edge_dist = abs(dx) - radius;
    let coverage = 1.0 - sstep(-fw, fw, edge_dist);

    let x_norm = clamp(dx / max(radius, 1e-4), -0.999, 0.999);
    let nz = sqrt(max(1.0 - x_norm * x_norm, 0.0));
    let ndotl = clamp01(x_norm * 0.48 + nz * 0.86);
    let diff = 0.30 + 0.70 * ndotl;

    // Arc-length warp around the cylinder silhouette.
    let u_warp = asin(x_norm) / 1.5707963;
    let freq = 28.0;
    let la = (u_warp * 0.85 + uvy * 1.15) * freq;
    let lb = (u_warp * 0.85 - uvy * 1.15) * freq;

    let da = abs(fract(la) - 0.5);
    let db = abs(fract(lb) - 0.5);
    let d_line = min(da, db);

    // Analytic pixel-footprint estimate for moire-free band-limited filtering.
    let du_dx = (1.0 / (radius * 1.5707963 * max(nz, 0.14))) / w;
    let dv_dy = 1.0 / h;
    let footprint = freq * sqrt((du_dx * 0.85) * (du_dx * 0.85) + (dv_dy * 1.15) * (dv_dy * 1.15));

    let strand_half = 0.085;
    let raw_net = 1.0 - sstep(strand_half - footprint, strand_half + footprint, d_line);
    let mean_density = 2.0 * (2.0 * strand_half) - (2.0 * strand_half) * (2.0 * strand_half);
    let nyquist_blend = sstep(0.18, 0.48, footprint);
    let net_mask = mix(raw_net, mean_density, nyquist_blend);

    let skin_r = 0.80 * diff;
    let skin_g = 0.56 * diff;
    let skin_b = 0.44 * diff;

    let spec = pow(max(nz, 0.0), 12.0) * 0.18;
    let net_r = 0.035 * diff + spec;
    let net_g = 0.032 * diff + spec;
    let net_b = 0.040 * diff + spec * 1.15;

    let limb_r = mix(skin_r, net_r, net_mask);
    let limb_g = mix(skin_g, net_g, net_mask);
    let limb_b = mix(skin_b, net_b, net_mask);

    let col_r = mix(bg_r, limb_r, coverage);
    let col_g = mix(bg_g, limb_g, coverage);
    let col_b = mix(bg_b, limb_b, coverage);

    let idx = gid.y * params.width + gid.x;
    out_pixels[idx] = pack_rgba8(col_r, col_g, col_b, 1.0);
}
"#;

/// WGSL compute shader for `BossSummonVfxBloom`: radial holographic summon ring and emissive bloom.
pub const SHADER_BOSS_SUMMON_VFX_BLOOM: &str = r#"
struct CaptureParams {
    width: u32,
    height: u32,
    scene_id: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> params: CaptureParams;
@group(0) @binding(1) var<storage, read_write> out_pixels: array<u32>;

fn clamp01(x: f32) -> f32 {
    return clamp(x, 0.0, 1.0);
}

fn pack_rgba8(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let ru = u32(floor(clamp01(r) * 255.0 + 0.5));
    let gu = u32(floor(clamp01(g) * 255.0 + 0.5));
    let bu = u32(floor(clamp01(b) * 255.0 + 0.5));
    let au = u32(floor(clamp01(a) * 255.0 + 0.5));
    return ru | (gu << 8u) | (bu << 16u) | (au << 24u);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }

    let w = f32(params.width);
    let h = f32(params.height);
    let uvx = (f32(gid.x) + 0.5) / w;
    let uvy = (f32(gid.y) + 0.5) / h;
    let px = uvx - 0.5;
    let py = uvy - 0.5;
    let r = sqrt(px * px + py * py);

    var theta = 0.0;
    if (abs(px) > 1e-6 || abs(py) > 1e-6) {
        theta = atan2(py, px);
    }

    let glyph = 0.65 + 0.35 * sin(theta * 12.0 + 0.5) * cos(theta * 6.0 - 0.3);
    let inner_d = (r - 0.25) / 0.012;
    let outer_d = (r - 0.34) / 0.010;
    let ring_core = exp(-inner_d * inner_d) * (0.85 + 0.65 * glyph);
    let ring_outer = exp(-outer_d * outer_d) * (0.55 + 0.45 * sin(theta * 18.0));
    let bloom_halo = exp(-abs(r - 0.25) * 9.5) * 0.55 + exp(-r * 7.5) * 0.90;
    let center_burst = 1.6 / (1.0 + r * r * 140.0);

    // Obsidian arena floor vignette + HDR emissive accumulation.
    let floor_v = 0.02 + 0.03 * exp(-r * r * 4.5);
    let hdr_r = floor_v * 0.9 + ring_core * 0.35 + ring_outer * 1.45 + bloom_halo * 0.38 + center_burst * 0.95;
    let hdr_g = floor_v * 1.0 + ring_core * 1.65 + ring_outer * 0.42 + bloom_halo * 0.52 + center_burst * 1.10;
    let hdr_b = floor_v * 1.3 + ring_core * 2.15 + ring_outer * 1.85 + bloom_halo * 0.95 + center_burst * 1.45;

    // Reinhard tone mapping into finite linear [0, 1].
    let col_r = hdr_r / (1.0 + hdr_r);
    let col_g = hdr_g / (1.0 + hdr_g);
    let col_b = hdr_b / (1.0 + hdr_b);

    let idx = gid.y * params.width + gid.x;
    out_pixels[idx] = pack_rgba8(col_r, col_g, col_b, 1.0);
}
"#;

/// Return the WGSL compute shader source matching `scene`.
#[must_use]
pub const fn shader_source_for_scene(scene: CanonicalDiffScene) -> &'static str {
    match scene {
        CanonicalDiffScene::CardFoilTabletop => SHADER_CARD_FOIL_TABLETOP,
        CanonicalDiffScene::HosierySheerGradient => SHADER_HOSIERY_SHEER_GRADIENT,
        CanonicalDiffScene::FishnetMoireStress => SHADER_FISHNET_MOIRE_STRESS,
        CanonicalDiffScene::BossSummonVfxBloom => SHADER_BOSS_SUMMON_VFX_BLOOM,
    }
}

/// Return all four canonical scene/shader pairs in deterministic order.
#[must_use]
pub const fn all_shader_sources() -> [(CanonicalDiffScene, &'static str); 4] {
    [
        (
            CanonicalDiffScene::CardFoilTabletop,
            SHADER_CARD_FOIL_TABLETOP,
        ),
        (
            CanonicalDiffScene::HosierySheerGradient,
            SHADER_HOSIERY_SHEER_GRADIENT,
        ),
        (
            CanonicalDiffScene::FishnetMoireStress,
            SHADER_FISHNET_MOIRE_STRESS,
        ),
        (
            CanonicalDiffScene::BossSummonVfxBloom,
            SHADER_BOSS_SUMMON_VFX_BLOOM,
        ),
    ]
}

/// Stable numeric identifier encoded in the uniform parameter block for `scene`.
#[must_use]
pub const fn scene_id(scene: CanonicalDiffScene) -> u32 {
    match scene {
        CanonicalDiffScene::CardFoilTabletop => 0,
        CanonicalDiffScene::HosierySheerGradient => 1,
        CanonicalDiffScene::FishnetMoireStress => 2,
        CanonicalDiffScene::BossSummonVfxBloom => 3,
    }
}

/// Serialize the 16-byte little-endian uniform block `[width, height, scene_id, 0]`.
#[must_use]
pub fn scene_uniform_bytes(scene: CanonicalDiffScene, width: u32, height: u32) -> [u8; 16] {
    let mut out = [0_u8; 16];
    out[0..4].copy_from_slice(&width.to_le_bytes());
    out[4..8].copy_from_slice(&height.to_le_bytes());
    out[8..12].copy_from_slice(&scene_id(scene).to_le_bytes());
    out
}

/// Compute `(x, y, z)` workgroup dispatch dimensions covering `width x height`.
#[must_use]
pub const fn workgroup_dispatch_size(width: u32, height: u32) -> (u32, u32, u32) {
    (
        width.div_ceil(WORKGROUP_SIZE),
        height.div_ceil(WORKGROUP_SIZE),
        1,
    )
}

/// Evaluate the exact CPU reference RGBA8 pixel for `scene` at `(x, y)` in a `width x height` image.
#[must_use]
pub fn evaluate_scene_pixel(
    scene: CanonicalDiffScene,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> [u8; 4] {
    if width == 0 || height == 0 {
        return [0, 0, 0, 0];
    }
    match scene {
        CanonicalDiffScene::CardFoilTabletop => eval_card_foil_tabletop(x, y, width, height),
        CanonicalDiffScene::HosierySheerGradient => {
            eval_hosiery_sheer_gradient(x, y, width, height)
        }
        CanonicalDiffScene::FishnetMoireStress => eval_fishnet_moire_stress(x, y, width, height),
        CanonicalDiffScene::BossSummonVfxBloom => eval_boss_summon_vfx_bloom(x, y, width, height),
    }
}

/// Render a full deterministic CPU reference frame for `scene` at `width x height`.
pub fn render_cpu_reference(
    scene: CanonicalDiffScene,
    width: u32,
    height: u32,
) -> Result<RgbaFrame, ef_diff_render::DiffRenderError> {
    if width == 0 || height == 0 {
        return RgbaFrame::new(width, height, Vec::new());
    }
    let len = (width as usize).saturating_mul(height as usize);
    let mut pixels = Vec::with_capacity(len);
    for y in 0..height {
        for x in 0..width {
            pixels.push(evaluate_scene_pixel(scene, x, y, width, height));
        }
    }
    RgbaFrame::new(width, height, pixels)
}

#[inline]
fn clamp01(x: f32) -> f32 {
    if !x.is_finite() {
        0.0
    } else {
        x.clamp(0.0, 1.0)
    }
}

#[inline]
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn sstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = (edge1 - edge0).max(1e-6);
    let t = clamp01((x - edge0) / denom);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn fract(x: f32) -> f32 {
    x - x.floor()
}

#[inline]
fn sd_round_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - bx + r;
    let qy = py.abs() - by + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn pack_rgba8_array(r: f32, g: f32, b: f32, a: f32) -> [u8; 4] {
    [
        (clamp01(r) * 255.0 + 0.5).floor() as u8,
        (clamp01(g) * 255.0 + 0.5).floor() as u8,
        (clamp01(b) * 255.0 + 0.5).floor() as u8,
        (clamp01(a) * 255.0 + 0.5).floor() as u8,
    ]
}

fn eval_card_foil_tabletop(x: u32, y: u32, width: u32, height: u32) -> [u8; 4] {
    let w = width as f32;
    let h = height as f32;
    let uvx = (x as f32 + 0.5) / w;
    let uvy = (y as f32 + 0.5) / h;
    let px = uvx - 0.5;
    let py = uvy - 0.5;
    let fw = 1.5 / w.min(h);

    let dist_center = (px * px + py * py).sqrt();
    let spot = (-dist_center * dist_center * 3.8).exp();
    let grain = 0.5 + 0.5 * (uvy * 68.0 + (uvx * 11.0).sin() * 1.6).sin();
    let table_r = (0.08 + 0.04 * grain) * (0.35 + 0.85 * spot);
    let table_g = (0.06 + 0.025 * grain) * (0.35 + 0.85 * spot);
    let table_b = (0.055 + 0.02 * grain) * (0.35 + 0.85 * spot);

    let sd_outer = sd_round_box(px, py, 0.28, 0.39, 0.032);
    let sd_inner = sd_round_box(px, py, 0.235, 0.345, 0.018);

    let shadow = 1.0 - 0.55 * (-sd_outer.max(0.0) * 18.0).exp();
    let mut col_r = table_r * shadow;
    let mut col_g = table_g * shadow;
    let mut col_b = table_b * shadow;

    let bezel_mask = 1.0 - sstep(-fw, fw, sd_outer);
    let bevel_t = clamp01(1.0 + sd_outer * 30.0);
    let bevel_lit = 0.55 + 0.45 * clamp01((-px - py) * 2.2 + 0.5);
    let frame_r = mix(0.68, 0.32, bevel_t) * bevel_lit;
    let frame_g = mix(0.54, 0.25, bevel_t) * bevel_lit;
    let frame_b = mix(0.24, 0.14, bevel_t) * bevel_lit;

    col_r = mix(col_r, frame_r, bezel_mask);
    col_g = mix(col_g, frame_g, bezel_mask);
    col_b = mix(col_b, frame_b, bezel_mask);

    let inner_mask = 1.0 - sstep(-fw, fw, sd_inner);
    let nx = px * 1.15;
    let ny = -py * 0.85;
    let nlen = (nx * nx + ny * ny + 1.0).sqrt();
    let ndotv = clamp01(1.0 / nlen);
    let fresnel = 0.12 + 0.88 * (1.0 - ndotv).max(0.0).powf(3.2);
    let phase = std::f32::consts::TAU
        * (0.95 * (px + py) + 0.45 * (1.0 - ndotv) + 0.09 * (px * 22.0 - py * 14.0).sin());
    let iri_r = 0.5 + 0.5 * phase.cos();
    let iri_g = 0.5 + 0.5 * (phase + 2.094_395_2).cos();
    let iri_b = 0.5 + 0.5 * (phase + 4.188_790_3).cos();
    let glint = (-((px + py * 0.72 + 0.06) / 0.09).powi(2)).exp() * 0.55;

    let base_r = 0.09 + 0.12 * (0.5 - py);
    let base_g = 0.11 + 0.14 * (0.5 - py);
    let base_b = 0.22 + 0.18 * (0.5 - py);
    let recess = 0.72 + 0.28 * clamp01(-sd_inner * 24.0);

    let foil_r = (mix(base_r, iri_r, 0.72 * fresnel) + glint * 0.9) * recess;
    let foil_g = (mix(base_g, iri_g, 0.72 * fresnel) + glint * 0.95) * recess;
    let foil_b = (mix(base_b, iri_b, 0.72 * fresnel) + glint) * recess;

    col_r = mix(col_r, foil_r, inner_mask);
    col_g = mix(col_g, foil_g, inner_mask);
    col_b = mix(col_b, foil_b, inner_mask);

    pack_rgba8_array(col_r, col_g, col_b, 1.0)
}

fn eval_hosiery_sheer_gradient(x: u32, y: u32, width: u32, height: u32) -> [u8; 4] {
    let w = width as f32;
    let h = height as f32;
    let uvx = (x as f32 + 0.5) / w;
    let uvy = (y as f32 + 0.5) / h;
    let fw = 1.5 / w.min(h);

    let bg_r = mix(0.05, 0.11, 1.0 - uvy);
    let bg_g = mix(0.055, 0.125, 1.0 - uvy);
    let bg_b = mix(0.08, 0.17, 1.0 - uvy);

    let radius = 0.27 - 0.055 * uvy + 0.025 * (uvy * std::f32::consts::PI).sin();
    let dx = uvx - 0.5;
    let edge_dist = dx.abs() - radius;
    let coverage = 1.0 - sstep(-fw, fw, edge_dist);

    let x_norm = (dx / radius.max(1e-4)).clamp(-0.999, 0.999);
    let nz = (1.0 - x_norm * x_norm).max(0.0).sqrt();
    let ndotv = nz.max(0.08);

    let ndotl = clamp01(x_norm * 0.52 - 0.18 * (uvy - 0.5) + nz * 0.84);
    let diff = 0.26 + 0.74 * ndotl;

    let strain_v = (uvy - 0.58) / 0.28;
    let strain = 0.18 + 0.34 * (-strain_v * strain_v).exp() * (1.0 - 0.35 * x_norm * x_norm);
    let base_density = 0.48;
    let optical_depth = (base_density * (1.0 - 0.55 * strain)) / ndotv.max(0.12);
    let transmittance = (-optical_depth).exp();

    let skin_r = 0.78 * diff;
    let skin_g = 0.54 * diff;
    let skin_b = 0.42 * diff;

    let silk_r = 0.055 * (0.45 + 0.55 * ndotl);
    let silk_g = 0.042 * (0.45 + 0.55 * ndotl);
    let silk_b = 0.058 * (0.45 + 0.55 * ndotl);

    let sheen = (1.0 - nz).max(0.0).powf(3.0) * 0.42;
    let limb_r = skin_r * transmittance + silk_r * (1.0 - transmittance) + sheen * 0.62;
    let limb_g = skin_g * transmittance + silk_g * (1.0 - transmittance) + sheen * 0.56;
    let limb_b = skin_b * transmittance + silk_b * (1.0 - transmittance) + sheen * 0.68;

    let col_r = mix(bg_r, limb_r, coverage);
    let col_g = mix(bg_g, limb_g, coverage);
    let col_b = mix(bg_b, limb_b, coverage);

    pack_rgba8_array(col_r, col_g, col_b, 1.0)
}

fn eval_fishnet_moire_stress(x: u32, y: u32, width: u32, height: u32) -> [u8; 4] {
    let w = width as f32;
    let h = height as f32;
    let uvx = (x as f32 + 0.5) / w;
    let uvy = (y as f32 + 0.5) / h;
    let fw = 1.5 / w.min(h);

    let bg_r = mix(0.08, 0.14, 1.0 - uvy);
    let bg_g = mix(0.085, 0.145, 1.0 - uvy);
    let bg_b = mix(0.10, 0.165, 1.0 - uvy);

    let radius = 0.34 - 0.04 * uvy;
    let dx = uvx - 0.5;
    let edge_dist = dx.abs() - radius;
    let coverage = 1.0 - sstep(-fw, fw, edge_dist);

    let x_norm = (dx / radius.max(1e-4)).clamp(-0.999, 0.999);
    let nz = (1.0 - x_norm * x_norm).max(0.0).sqrt();
    let ndotl = clamp01(x_norm * 0.48 + nz * 0.86);
    let diff = 0.30 + 0.70 * ndotl;

    let u_warp = x_norm.asin() / std::f32::consts::FRAC_PI_2;
    let freq = 28.0_f32;
    let la = (u_warp * 0.85 + uvy * 1.15) * freq;
    let lb = (u_warp * 0.85 - uvy * 1.15) * freq;

    let da = (fract(la) - 0.5).abs();
    let db = (fract(lb) - 0.5).abs();
    let d_line = da.min(db);

    let du_dx = (1.0 / (radius * std::f32::consts::FRAC_PI_2 * nz.max(0.14))) / w;
    let dv_dy = 1.0 / h;
    let footprint =
        freq * ((du_dx * 0.85) * (du_dx * 0.85) + (dv_dy * 1.15) * (dv_dy * 1.15)).sqrt();

    let strand_half = 0.085_f32;
    let raw_net = 1.0 - sstep(strand_half - footprint, strand_half + footprint, d_line);
    let mean_density = 2.0 * (2.0 * strand_half) - (2.0 * strand_half) * (2.0 * strand_half);
    let nyquist_blend = sstep(0.18, 0.48, footprint);
    let net_mask = mix(raw_net, mean_density, nyquist_blend);

    let skin_r = 0.80 * diff;
    let skin_g = 0.56 * diff;
    let skin_b = 0.44 * diff;

    let spec = nz.max(0.0).powf(12.0) * 0.18;
    let net_r = 0.035 * diff + spec;
    let net_g = 0.032 * diff + spec;
    let net_b = 0.040 * diff + spec * 1.15;

    let limb_r = mix(skin_r, net_r, net_mask);
    let limb_g = mix(skin_g, net_g, net_mask);
    let limb_b = mix(skin_b, net_b, net_mask);

    let col_r = mix(bg_r, limb_r, coverage);
    let col_g = mix(bg_g, limb_g, coverage);
    let col_b = mix(bg_b, limb_b, coverage);

    pack_rgba8_array(col_r, col_g, col_b, 1.0)
}

fn eval_boss_summon_vfx_bloom(x: u32, y: u32, width: u32, height: u32) -> [u8; 4] {
    let w = width as f32;
    let h = height as f32;
    let uvx = (x as f32 + 0.5) / w;
    let uvy = (y as f32 + 0.5) / h;
    let px = uvx - 0.5;
    let py = uvy - 0.5;
    let r = (px * px + py * py).sqrt();

    let theta = if px.abs() > 1e-6 || py.abs() > 1e-6 {
        py.atan2(px)
    } else {
        0.0
    };

    let glyph = 0.65 + 0.35 * (theta * 12.0 + 0.5).sin() * (theta * 6.0 - 0.3).cos();
    let inner_d = (r - 0.25) / 0.012;
    let outer_d = (r - 0.34) / 0.010;
    let ring_core = (-inner_d * inner_d).exp() * (0.85 + 0.65 * glyph);
    let ring_outer = (-outer_d * outer_d).exp() * (0.55 + 0.45 * (theta * 18.0).sin());
    let bloom_halo = (-(r - 0.25).abs() * 9.5).exp() * 0.55 + (-r * 7.5).exp() * 0.90;
    let center_burst = 1.6 / (1.0 + r * r * 140.0);

    let floor_v = 0.02 + 0.03 * (-r * r * 4.5).exp();
    let hdr_r = floor_v * 0.9
        + ring_core * 0.35
        + ring_outer * 1.45
        + bloom_halo * 0.38
        + center_burst * 0.95;
    let hdr_g = floor_v * 1.0
        + ring_core * 1.65
        + ring_outer * 0.42
        + bloom_halo * 0.52
        + center_burst * 1.10;
    let hdr_b = floor_v * 1.3
        + ring_core * 2.15
        + ring_outer * 1.85
        + bloom_halo * 0.95
        + center_burst * 1.45;

    let col_r = hdr_r / (1.0 + hdr_r);
    let col_g = hdr_g / (1.0 + hdr_g);
    let col_b = hdr_b / (1.0 + hdr_b);

    pack_rgba8_array(col_r, col_g, col_b, 1.0)
}
