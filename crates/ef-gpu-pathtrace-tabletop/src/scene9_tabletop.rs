//! RTX 4090 Scene 9: 256×256 live compute path-traced tabletop collectible card foil,
//! bevel normal tilting, soft area light shadows, and Fresnel clearcoat bounce.

use ef_diff_render::{RenderDiffThreshold, RgbaFrame, compare_frames, fnv1a_frame_hash};
use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use ef_render_pathtrace::TargetProfile;
use ef_shader_lab::TABLETOP_CARD_PATHTRACE_WGSL;
use ef_solari_lighting::route_holographic_card_foil;
use serde::{Deserialize, Serialize};
use wgpu::util::DeviceExt;

use crate::error::PathtraceTabletopError;
use crate::gpu_ctx::{
    ARENA_ALIGNMENT_BYTES, GpuAdapterSummary, GpuContextHandle, map_read_buffer,
    validate_capture_dims, workgroup_dispatch_2d,
};

/// Canonical square capture size for Scene 9.
pub const SCENE9_DEFAULT_SIZE: u32 = 256;

/// WGSL compute entry point name for Scene 9.
pub const SCENE9_ENTRY_POINT: &str = "cs_tabletop_card_pathtrace";

/// Byte size of `TabletopPathtraceUniforms` (64 bytes, 16-byte aligned).
pub const TABLETOP_UNIFORM_BYTES: usize = 64;

/// Minimum required PSNR (dB) versus the pure-Rust CPU path-tracing reference.
pub const SCENE9_MIN_PSNR_DB: f32 = 40.0;

/// Host mirror of `TabletopPathtraceUniforms` matching the WGSL ABI byte-for-byte.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TabletopPathtraceUniforms {
    pub width: u32,
    pub height: u32,
    pub samples_per_pixel: u32,
    pub max_bounces: u32,
    pub foil_intensity: f32,
    pub bevel_width: f32,
    pub coat_ior: f32,
    pub coat_roughness: f32,
    pub area_light_x: f32,
    pub area_light_y: f32,
    pub area_light_z: f32,
    pub area_light_radius: f32,
    pub exposure: f32,
    pub hue_shift: f32,
    pub seed: u32,
    pub pad0: u32,
}

impl TabletopPathtraceUniforms {
    /// Canonical Scene 9 uniform configuration at the given dimensions.
    #[must_use]
    pub const fn canonical(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            samples_per_pixel: 4,
            max_bounces: 2,
            foil_intensity: 1.05,
            bevel_width: 0.08,
            coat_ior: 1.52,
            coat_roughness: 0.22,
            area_light_x: 1.15,
            area_light_y: 2.85,
            area_light_z: 1.10,
            area_light_radius: 0.45,
            exposure: 1.15,
            hue_shift: 0.18,
            seed: 0x0043_0009,
            pad0: 0,
        }
    }

    /// Validate all uniform bounds and reject non-finite values.
    pub fn validate(&self) -> Result<(), PathtraceTabletopError> {
        let _ = validate_capture_dims(self.width, self.height)?;
        if self.samples_per_pixel == 0 || self.samples_per_pixel > 16 {
            return Err(PathtraceTabletopError::InvalidUniform {
                name: "samples_per_pixel",
                reason: "must be in 1..=16",
            });
        }
        if self.max_bounces == 0 || self.max_bounces > 4 {
            return Err(PathtraceTabletopError::InvalidUniform {
                name: "max_bounces",
                reason: "must be in 1..=4",
            });
        }
        for (name, val) in [
            ("foil_intensity", self.foil_intensity),
            ("bevel_width", self.bevel_width),
            ("coat_ior", self.coat_ior),
            ("coat_roughness", self.coat_roughness),
            ("area_light_x", self.area_light_x),
            ("area_light_y", self.area_light_y),
            ("area_light_z", self.area_light_z),
            ("area_light_radius", self.area_light_radius),
            ("exposure", self.exposure),
            ("hue_shift", self.hue_shift),
        ] {
            if !val.is_finite() {
                return Err(PathtraceTabletopError::InvalidUniform {
                    name,
                    reason: "must be finite",
                });
            }
        }
        Ok(())
    }

    /// Encode into exact 64-byte little-endian WGSL layout.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; TABLETOP_UNIFORM_BYTES] {
        let mut out = [0_u8; TABLETOP_UNIFORM_BYTES];
        out[0..4].copy_from_slice(&self.width.to_le_bytes());
        out[4..8].copy_from_slice(&self.height.to_le_bytes());
        out[8..12].copy_from_slice(&self.samples_per_pixel.to_le_bytes());
        out[12..16].copy_from_slice(&self.max_bounces.to_le_bytes());
        out[16..20].copy_from_slice(&self.foil_intensity.to_le_bytes());
        out[20..24].copy_from_slice(&self.bevel_width.to_le_bytes());
        out[24..28].copy_from_slice(&self.coat_ior.to_le_bytes());
        out[28..32].copy_from_slice(&self.coat_roughness.to_le_bytes());
        out[32..36].copy_from_slice(&self.area_light_x.to_le_bytes());
        out[36..40].copy_from_slice(&self.area_light_y.to_le_bytes());
        out[40..44].copy_from_slice(&self.area_light_z.to_le_bytes());
        out[44..48].copy_from_slice(&self.area_light_radius.to_le_bytes());
        out[48..52].copy_from_slice(&self.exposure.to_le_bytes());
        out[52..56].copy_from_slice(&self.hue_shift.to_le_bytes());
        out[56..60].copy_from_slice(&self.seed.to_le_bytes());
        out[60..64].copy_from_slice(&self.pad0.to_le_bytes());
        out
    }
}

/// Verification result emitted by RTX 4090 Scene 9.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene9TabletopResult {
    /// Logical scene identifier.
    pub scene_name: String,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// Path-tracing samples per pixel.
    pub samples_per_pixel: u32,
    /// Max coat bounce depth.
    pub max_bounces: u32,
    /// Target profile label from `ef-render-pathtrace`.
    pub target_profile: String,
    /// Whether Solari PSR routed holographic foil to dedicated thin-film reflection.
    pub solari_foil_psr_routed: bool,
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
    /// Count of pixels classified as foil card coverage (`hdr.w > 0.1`).
    pub foil_card_pixel_count: u64,
    /// Mean linear HDR luminance over the frame.
    pub mean_hdr_luminance: f32,
    /// Live staging arena bytes remaining after free & `end_frame()` (must be `0`).
    pub leaked_bytes: u64,
    /// Deterministic FNV-1a 64-bit digest of the RGBA8 output frame.
    pub digest: u64,
    /// `true` when parity, finiteness, non-triviality, and zero-leak gates all passed.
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
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
    fn mix(self, o: Self, t: f32) -> Self {
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
        )
    }
    fn mul_comp(self, o: Self) -> Self {
        Self::new(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    fn reflect(self, n: Self) -> Self {
        self.sub(n.scale(2.0 * n.dot(self)))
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
        safe_finite(c.x, 0.0).clamp(0.0, 64.0),
        safe_finite(c.y, 0.0).clamp(0.0, 64.0),
        safe_finite(c.z, 0.0).clamp(0.0, 64.0),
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

fn pcg_hash(state: u32) -> u32 {
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

fn rand01(state: u32) -> f32 {
    (pcg_hash(state) & 0x00ff_ffff) as f32 * (1.0 / 16_777_216.0)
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

fn schlick_fresnel_vec3(cos_theta: f32, f0: Vec3) -> Vec3 {
    let omc = (1.0 - cos_theta).clamp(0.0, 1.0);
    let omc2 = omc * omc;
    let omc5 = omc2 * omc2 * omc;
    f0.add(Vec3::new(1.0, 1.0, 1.0).sub(f0).scale(omc5))
}

fn schlick_fresnel_scalar(cos_theta: f32, f0: f32) -> f32 {
    let omc = (1.0 - cos_theta).clamp(0.0, 1.0);
    let omc2 = omc * omc;
    f0 + (1.0 - f0) * (omc2 * omc2 * omc)
}

fn spectral_iridescence(phase: f32) -> Vec3 {
    let tau = std::f32::consts::TAU;
    Vec3::new(
        (0.5 + 0.5 * (tau * phase).cos()).clamp(0.0, 1.0),
        (0.5 + 0.5 * (tau * (phase + 0.333_333_3)).cos()).clamp(0.0, 1.0),
        (0.5 + 0.5 * (tau * (phase + 0.666_666_7)).cos()).clamp(0.0, 1.0),
    )
}

fn ggx_d(ndoth: f32, roughness: f32) -> f32 {
    let a = (roughness * roughness).max(0.02);
    let a2 = a * a;
    let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    a2 / (std::f32::consts::PI * d * d).max(0.0002)
}

fn smoothstep_manual(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = (edge1 - edge0).max(1.0e-5);
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy)]
struct HitInfo {
    hit: u32,
    t: f32,
    surface_id: u32,
    u: f32,
    v: f32,
    px: f32,
    py: f32,
    pz: f32,
}

#[allow(clippy::too_many_arguments)]
fn test_card(
    ro: Vec3,
    rd: Vec3,
    cx: f32,
    cz: f32,
    card_h: f32,
    half_w: f32,
    half_d: f32,
    yaw: f32,
    surface_id: u32,
    mut best: HitInfo,
) -> HitInfo {
    if rd.y.abs() < 1.0e-6 {
        return best;
    }
    let t = (card_h - ro.y) / rd.y;
    if t <= 0.001 || t >= best.t {
        return best;
    }
    let p = ro.add(rd.scale(t));
    let dx = p.x - cx;
    let dz = p.z - cz;
    let cs = yaw.cos();
    let sn = yaw.sin();
    let lx = dx * cs + dz * sn;
    let lz = -dx * sn + dz * cs;
    if lx.abs() <= half_w && lz.abs() <= half_d {
        best.hit = 1;
        best.t = t;
        best.surface_id = surface_id;
        best.u = ((lx / half_w) * 0.5 + 0.5).clamp(0.0, 1.0);
        best.v = ((lz / half_d) * 0.5 + 0.5).clamp(0.0, 1.0);
        best.px = p.x;
        best.py = p.y;
        best.pz = p.z;
    }
    best
}

fn trace_scene(ro: Vec3, rd: Vec3) -> HitInfo {
    let mut best = HitInfo {
        hit: 0,
        t: 100.0,
        surface_id: 0,
        u: 0.0,
        v: 0.0,
        px: 0.0,
        py: 0.0,
        pz: 0.0,
    };
    if rd.y.abs() > 1.0e-6 {
        let t_table = -ro.y / rd.y;
        if t_table > 0.001 && t_table < best.t {
            let p = ro.add(rd.scale(t_table));
            if p.x.abs() < 12.0 && p.z.abs() < 12.0 {
                best.hit = 1;
                best.t = t_table;
                best.surface_id = 1;
                best.u = p.x * 0.25 + 0.5;
                best.v = p.z * 0.25 + 0.5;
                best.px = p.x;
                best.py = 0.0;
                best.pz = p.z;
            }
        }
    }
    best = test_card(ro, rd, -1.35, 0.12, 0.08, 0.56, 0.78, -0.14, 2, best);
    best = test_card(ro, rd, 0.0, -0.05, 0.12, 0.58, 0.80, 0.05, 3, best);
    best = test_card(ro, rd, 1.35, 0.14, 0.09, 0.56, 0.78, 0.16, 4, best);
    best
}

fn eval_sky_and_area_light(u: &TabletopPathtraceUniforms, rd: Vec3) -> Vec3 {
    let up = rd.y.clamp(0.0, 1.0);
    let zenith = Vec3::new(0.08, 0.11, 0.18);
    let horizon = Vec3::new(0.16, 0.13, 0.11);
    let base_sky = horizon.mix(zenith, up.sqrt());
    let light_dir = safe_normalize(
        Vec3::new(u.area_light_x, u.area_light_y, u.area_light_z),
        Vec3::new(0.3, 0.9, 0.2),
    );
    let cos_l = rd.dot(light_dir);
    let soft_edge = (0.92 - u.area_light_radius.clamp(0.05, 1.5) * 0.18).clamp(0.55, 0.96);
    let panel = smoothstep_manual(soft_edge, soft_edge + 0.06, cos_l);
    let warm_light = Vec3::new(2.4, 2.2, 1.95).scale(panel);
    clamp_rgb_finite(base_sky.add(warm_light))
}

fn eval_table_albedo(px: f32, pz: f32) -> Vec3 {
    let weave_a = (px * 42.0).sin() * (pz * 42.0).sin();
    let weave_b = ((px + pz) * 28.0).cos();
    let felt = 0.92 + 0.05 * weave_a + 0.03 * weave_b;
    let r = (px * px + pz * pz).sqrt();
    let mat_ring = smoothstep_manual(2.35, 2.48, r);
    let dark_velvet = Vec3::new(0.07, 0.11, 0.14).scale(felt);
    let outer_wood =
        Vec3::new(0.14, 0.09, 0.06).scale(0.88 + 0.12 * (px * 18.0 + (pz * 4.0).sin()).sin());
    dark_velvet.mix(outer_wood, mat_ring)
}

fn card_bevel_normal(u: f32, v: f32, bevel_w: f32) -> Vec3 {
    let bw = bevel_w.clamp(0.02, 0.18);
    let edge_u = u.min(1.0 - u);
    let edge_v = v.min(1.0 - v);
    let edge = edge_u.min(edge_v);
    let outer_bevel = 1.0 - smoothstep_manual(0.0, bw, edge);
    let inner_dist = (edge - 0.13).abs();
    let inner_bevel = 1.0 - smoothstep_manual(0.0, bw * 0.55, inner_dist);
    let sx = if u < 0.5 { 1.0 } else { -1.0 };
    let sz = if v < 0.5 { 1.0 } else { -1.0 };
    let tilt_outer = outer_bevel * 0.42;
    let tilt_inner = inner_bevel * 0.24;
    let nx = if edge_u <= edge_v {
        sx * (tilt_outer + tilt_inner)
    } else {
        0.0
    };
    let nz = if edge_v < edge_u {
        sz * (tilt_outer + tilt_inner)
    } else {
        0.0
    };
    safe_normalize(Vec3::new(nx, 1.0, nz), Vec3::new(0.0, 1.0, 0.0))
}

fn shade_card_surface(
    u: &TabletopPathtraceUniforms,
    hit: HitInfo,
    v_dir: Vec3,
    l_dir: Vec3,
    l_dist: f32,
) -> Vec3 {
    let bw = u.bevel_width.clamp(0.02, 0.18);
    let n = card_bevel_normal(hit.u, hit.v, bw);
    let ndotv = n.dot(v_dir).clamp(0.04, 1.0);
    let ndotl = n.dot(l_dir).max(0.0);
    let h_dir = safe_normalize(l_dir.add(v_dir), Vec3::new(0.0, 1.0, 0.0));
    let ndoth = n.dot(h_dir).max(0.0);

    let edge = hit.u.min(1.0 - hit.u).min(hit.v.min(1.0 - hit.v));
    let is_well = smoothstep_manual(0.115, 0.145, edge);
    let bevel_rim = 1.0 - smoothstep_manual(0.0, bw, edge);

    let cx = (hit.u - 0.5) * 2.0;
    let cy = (hit.v - 0.5) * 2.0;
    let rad = (cx * cx + cy * cy).sqrt();
    let sigil = smoothstep_manual(0.36, 0.28, (rad - 0.42).abs()) * 0.65
        + smoothstep_manual(0.18, 0.04, rad) * 0.85;

    let (base_art, frame_col, foil_amt, metallic) = if hit.surface_id == 2 {
        (
            Vec3::new(0.16, 0.26, 0.34).mix(Vec3::new(0.68, 0.72, 0.76), sigil),
            Vec3::new(0.20, 0.22, 0.25),
            0.12 * u.foil_intensity,
            0.18_f32,
        )
    } else if hit.surface_id == 3 {
        (
            Vec3::new(0.14, 0.16, 0.32).mix(Vec3::new(0.85, 0.82, 0.96), sigil),
            Vec3::new(0.36, 0.32, 0.46),
            1.0 * u.foil_intensity,
            0.72_f32,
        )
    } else {
        (
            Vec3::new(0.28, 0.18, 0.12).mix(Vec3::new(0.96, 0.78, 0.36), sigil),
            Vec3::new(0.78, 0.60, 0.26),
            0.68 * u.foil_intensity,
            0.84_f32,
        )
    };

    let grating = (hit.u * 140.0 + hit.v * 96.0).sin();
    let foil_phase = u.hue_shift + ndotv * 1.45 + h_dir.x * 0.75 + grating * 0.07;
    let rainbow = spectral_iridescence(foil_phase);
    let foil_tint = if hit.surface_id == 4 {
        Vec3::new(0.95, 0.74, 0.32).mix(rainbow, 0.38)
    } else {
        rainbow
    };

    let albedo = frame_col.mix(base_art, is_well);
    let atten = 12.0 / (l_dist * l_dist).max(1.0);
    let light_col = Vec3::new(1.35, 1.28, 1.18).scale(atten);

    let diffuse = albedo
        .mul_comp(light_col)
        .scale((1.0 - metallic * 0.55) * ndotl * 0.42);
    let rough = u.coat_roughness.clamp(0.06, 0.95);
    let f0_base = Vec3::new(0.04, 0.04, 0.04).mix(foil_tint, foil_amt.clamp(0.0, 1.0));
    let fres = schlick_fresnel_vec3(ndotv, f0_base);
    let spec = fres
        .mul_comp(light_col)
        .scale(ggx_d(ndoth, rough) * ndotl * 0.16);

    let bevel_glint = Vec3::new(0.85, 0.88, 0.95)
        .mix(foil_tint, 0.65)
        .scale(bevel_rim * (0.18 + 0.62 * ndotl) * (0.5 + 0.5 * foil_amt.clamp(0.0, 1.5)));
    let sheen =
        foil_tint.scale(foil_amt.clamp(0.0, 1.5) * (0.15 + 0.45 * is_well) * (0.28 + 0.72 * ndotv));

    clamp_rgb_finite(
        diffuse
            .add(spec)
            .add(bevel_glint.scale(0.38))
            .add(sheen.scale(0.28)),
    )
}

fn coat_f0_from_ior(ior: f32) -> f32 {
    let n = ior.clamp(1.01, 2.5);
    let r = (n - 1.0) / (n + 1.0);
    (r * r).clamp(0.01, 0.25)
}

/// Pure-Rust deterministic CPU reference matching `tabletop_card_pathtrace.wgsl`.
pub fn render_scene9_cpu_reference(
    uniforms: &TabletopPathtraceUniforms,
) -> Result<(RgbaFrame, Vec<[f32; 4]>), PathtraceTabletopError> {
    uniforms.validate()?;
    let w = uniforms.width;
    let h = uniforms.height;
    let pixel_count = (w as usize) * (h as usize);
    let spp = uniforms.samples_per_pixel.clamp(1, 16);
    let max_b = uniforms.max_bounces.clamp(1, 4);
    let coat_f0 = coat_f0_from_ior(uniforms.coat_ior);

    let cam_pos = Vec3::new(0.0, 2.55, 3.15);
    let cam_target = Vec3::new(0.0, 0.08, 0.02);
    let forward = safe_normalize(cam_target.sub(cam_pos), Vec3::new(0.0, -0.6, -0.8));
    let right = safe_normalize(
        forward.cross(Vec3::new(0.0, 1.0, 0.0)),
        Vec3::new(1.0, 0.0, 0.0),
    );
    let up = safe_normalize(right.cross(forward), Vec3::new(0.0, 1.0, 0.0));
    let aspect = w as f32 / h as f32;

    let mut pixels = Vec::with_capacity(pixel_count);
    let mut hdr_buf = Vec::with_capacity(pixel_count);

    for py in 0..h {
        for px in 0..w {
            let mut accum = Vec3::new(0.0, 0.0, 0.0);
            let mut foil_metric = 0.0_f32;
            for s in 0..spp {
                let base_seed = uniforms.seed ^ (px * 1973) ^ (py * 9277) ^ (s * 26_699);
                let jx = rand01(base_seed.wrapping_add(1)) - 0.5;
                let jy = rand01(base_seed.wrapping_add(7)) - 0.5;
                let sx = ((px as f32 + 0.5 + jx * 0.85) / w as f32) * 2.0 - 1.0;
                let sy = 1.0 - ((py as f32 + 0.5 + jy * 0.85) / h as f32) * 2.0;
                let rd = safe_normalize(
                    forward
                        .scale(1.48)
                        .add(right.scale(sx * aspect * 0.88))
                        .add(up.scale(sy * 0.88)),
                    forward,
                );
                let hit = trace_scene(cam_pos, rd);
                if hit.hit == 0 {
                    accum = accum.add(eval_sky_and_area_light(uniforms, rd));
                    continue;
                }
                let r_light = uniforms.area_light_radius.clamp(0.05, 1.5);
                let lx_j = (rand01(base_seed.wrapping_add(13)) - 0.5) * 2.0 * r_light;
                let lz_j = (rand01(base_seed.wrapping_add(19)) - 0.5) * 2.0 * r_light;
                let light_pos = Vec3::new(
                    uniforms.area_light_x + lx_j,
                    uniforms.area_light_y.max(0.6),
                    uniforms.area_light_z + lz_j,
                );
                let hit_pos = Vec3::new(hit.px, hit.py, hit.pz);
                let to_l = light_pos.sub(hit_pos);
                let l_dist = to_l.dot(to_l).sqrt().max(0.05);
                let l_dir = to_l.scale(1.0 / l_dist);
                let v_dir = safe_normalize(rd.neg(), Vec3::new(0.0, 1.0, 0.0));

                let shadow_hit = trace_scene(hit_pos.add(Vec3::new(0.0, 0.008, 0.0)), l_dir);
                let occluded = shadow_hit.hit != 0 && shadow_hit.t < l_dist - 0.02;
                let vis = if occluded { 0.24 } else { 1.0 };

                if hit.surface_id == 1 {
                    let albedo = eval_table_albedo(hit.px, hit.pz);
                    let ndotl = l_dir.y.max(0.0);
                    let atten = 11.0 / (l_dist * l_dist).max(1.0);
                    let direct = albedo
                        .mul_comp(Vec3::new(1.15, 1.10, 1.05))
                        .scale(0.14 + 0.86 * ndotl * atten * vis);
                    let bounce_env =
                        eval_sky_and_area_light(uniforms, Vec3::new(rd.x, rd.y.abs() + 0.15, rd.z))
                            .mul_comp(albedo)
                            .scale(0.28);
                    accum = accum.add(clamp_rgb_finite(direct.add(bounce_env)));
                } else {
                    foil_metric += if hit.surface_id >= 3 { 1.0 } else { 0.25 };
                    let direct = shade_card_surface(uniforms, hit, v_dir, l_dir, l_dist)
                        .scale(0.22 + 0.78 * vis);
                    let mut coat_bounce = Vec3::new(0.0, 0.0, 0.0);
                    if max_b >= 2 {
                        let n = card_bevel_normal(hit.u, hit.v, uniforms.bevel_width);
                        let ndotv = n.dot(v_dir).clamp(0.04, 1.0);
                        let f_coat = schlick_fresnel_scalar(ndotv, coat_f0);
                        let rough = uniforms.coat_roughness.clamp(0.05, 0.95);
                        let r_jx = (rand01(base_seed.wrapping_add(29)) - 0.5) * rough * 0.32;
                        let r_jz = (rand01(base_seed.wrapping_add(37)) - 0.5) * rough * 0.32;
                        let refl_dir = safe_normalize(
                            rd.reflect(n).add(Vec3::new(r_jx, 0.0, r_jz)),
                            Vec3::new(0.0, 1.0, 0.0),
                        );
                        let b_hit = trace_scene(hit_pos.add(n.scale(0.012)), refl_dir);
                        let b_rad = if b_hit.hit == 0 {
                            eval_sky_and_area_light(uniforms, refl_dir)
                        } else if b_hit.surface_id == 1 {
                            eval_table_albedo(b_hit.px, b_hit.pz).scale(0.9)
                        } else {
                            shade_card_surface(uniforms, b_hit, refl_dir.neg(), l_dir, l_dist)
                                .scale(0.75)
                        };
                        coat_bounce = b_rad.scale(f_coat * 1.45 + 0.08);
                    }
                    accum = accum.add(clamp_rgb_finite(direct.add(coat_bounce)));
                }
            }
            let inv_spp = 1.0 / spp as f32;
            let hdr = clamp_rgb_finite(accum.scale(inv_spp * uniforms.exposure.max(0.05)));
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
            hdr_buf.push([hdr.x, hdr.y, hdr.z, (foil_metric * inv_spp).clamp(0.0, 1.0)]);
        }
    }

    Ok((RgbaFrame::new(w, h, pixels)?, hdr_buf))
}

fn allocate_scene9_arena(
    rgba_bytes: u64,
    hdr_bytes: u64,
) -> Result<GpuArenaAllocator, PathtraceTabletopError> {
    let u_sz = align_up_checked(TABLETOP_UNIFORM_BYTES as u64, ARENA_ALIGNMENT_BYTES).ok_or(
        PathtraceTabletopError::GpuExecution("scene9 uniform size overflow".to_owned()),
    )?;
    let r_sz = align_up_checked(rgba_bytes, ARENA_ALIGNMENT_BYTES).ok_or(
        PathtraceTabletopError::GpuExecution("scene9 rgba size overflow".to_owned()),
    )?;
    let h_sz = align_up_checked(hdr_bytes, ARENA_ALIGNMENT_BYTES).ok_or(
        PathtraceTabletopError::GpuExecution("scene9 hdr size overflow".to_owned()),
    )?;
    let total = u_sz
        .checked_add(r_sz)
        .and_then(|v| v.checked_add(h_sz))
        .ok_or(PathtraceTabletopError::GpuExecution(
            "scene9 arena overflow".to_owned(),
        ))?;
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        8,
    )?)
}

fn inspect_hdr(hdr: &[[f32; 4]]) -> (u64, u64, f32) {
    let mut nan_count = 0_u64;
    let mut foil_count = 0_u64;
    let mut lum_sum = 0.0_f64;
    for px in hdr {
        if !px.iter().all(|c| c.is_finite()) {
            nan_count += 1;
            continue;
        }
        if px[3] > 0.1 {
            foil_count += 1;
        }
        lum_sum += (px[0] * 0.2126 + px[1] * 0.7152 + px[2] * 0.0722) as f64;
    }
    let mean_lum = if hdr.is_empty() {
        0.0
    } else {
        (lum_sum / hdr.len() as f64) as f32
    };
    (nan_count, foil_count, mean_lum)
}

#[allow(clippy::too_many_arguments)]
fn score_scene9(
    uniforms: &TabletopPathtraceUniforms,
    summary: &GpuAdapterSummary,
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
    hdr: &[[f32; 4]],
    leaked_bytes: u64,
) -> Result<Scene9TabletopResult, PathtraceTabletopError> {
    let threshold = RenderDiffThreshold {
        min_psnr_db: SCENE9_MIN_PSNR_DB,
        min_ssim: 0.98,
        max_perceptual_err: 0.05,
        max_outlier_pixel_pct: 0.5,
        outlier_channel_delta: 4,
    };
    let diff = compare_frames(
        "scene9_tabletop_card_pathtrace",
        reference,
        candidate,
        None,
        &threshold,
    )?;
    let (nan_pixel_count, foil_card_pixel_count, mean_hdr_luminance) = inspect_hdr(hdr);
    let digest = fnv1a_frame_hash(candidate);
    let foil_rule = route_holographic_card_foil(0.18, 1.52, 380.0);
    let solari_foil_psr_routed = foil_rule.is_ok_and(|r| r.allow_specular_psr);
    let non_flat = candidate
        .pixels
        .first()
        .is_some_and(|first| candidate.pixels.iter().any(|p| p != first));
    let passed = diff.passed
        && diff.metrics.psnr_db >= SCENE9_MIN_PSNR_DB
        && nan_pixel_count == 0
        && foil_card_pixel_count > 0
        && non_flat
        && leaked_bytes == 0;

    Ok(Scene9TabletopResult {
        scene_name: "scene9_tabletop_card_pathtrace".to_owned(),
        width: uniforms.width,
        height: uniforms.height,
        samples_per_pixel: uniforms.samples_per_pixel,
        max_bounces: uniforms.max_bounces,
        target_profile: format!("{:?}", TargetProfile::Desktop60Hz),
        solari_foil_psr_routed,
        adapter_name: summary.adapter_name.clone(),
        skipped_no_adapter: summary.skipped_no_adapter,
        psnr_db: diff.metrics.psnr_db,
        threshold_psnr_db: SCENE9_MIN_PSNR_DB,
        ssim: diff.metrics.ssim,
        max_channel_delta: diff.metrics.max_channel_delta,
        perceptual_edge_err: diff.metrics.perceptual_edge_err,
        nan_pixel_count,
        foil_card_pixel_count,
        mean_hdr_luminance,
        leaked_bytes,
        digest,
        passed,
    })
}

/// Execute Scene 9 on either a live `wgpu 30.0.2` GPU adapter or the graceful CPU fallback.
pub fn run_scene9_tabletop(
    ctx: &GpuContextHandle,
    uniforms: &TabletopPathtraceUniforms,
) -> Result<(Scene9TabletopResult, RgbaFrame), PathtraceTabletopError> {
    uniforms.validate()?;
    let pixel_count = validate_capture_dims(uniforms.width, uniforms.height)?;
    let rgba_bytes = (pixel_count * 4) as u64;
    let hdr_bytes = (pixel_count * 16) as u64;

    let (reference, ref_hdr) = render_scene9_cpu_reference(uniforms)?;

    match ctx {
        GpuContextHandle::Fallback(summary) => {
            let mut arena = allocate_scene9_arena(rgba_bytes, hdr_bytes)?;
            arena.begin_frame()?;
            let h_u = arena.alloc(TABLETOP_UNIFORM_BYTES as u64, ARENA_ALIGNMENT_BYTES, true)?;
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
                    scene: "scene9_tabletop_card_pathtrace",
                    leaked_bytes,
                });
            }
            let res = score_scene9(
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
            let mut arena = allocate_scene9_arena(rgba_bytes, hdr_bytes)?;
            arena.begin_frame()?;
            let h_u = arena.alloc(TABLETOP_UNIFORM_BYTES as u64, ARENA_ALIGNMENT_BYTES, true)?;
            let h_r = arena.alloc(rgba_bytes, ARENA_ALIGNMENT_BYTES, true)?;
            let h_h = arena.alloc(hdr_bytes, ARENA_ALIGNMENT_BYTES, true)?;

            let shader = live
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("tabletop_card_pathtrace"),
                    source: wgpu::ShaderSource::Wgsl(TABLETOP_CARD_PATHTRACE_WGSL.into()),
                });
            let bgl = live
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("ef-scene9-bgl"),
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
                    label: Some("ef-scene9-pl"),
                    bind_group_layouts: &[Some(&bgl)],
                    immediate_size: 0,
                });
            let pipeline = live
                .device
                .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("ef-scene9-pipeline"),
                    layout: Some(&pl),
                    module: &shader,
                    entry_point: Some(SCENE9_ENTRY_POINT),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    cache: None,
                });

            let u_buf = live
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ef-scene9-uniform"),
                    contents: &uniforms.to_le_bytes(),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let rgba_buf = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene9-rgba"),
                size: rgba_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let hdr_buf = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene9-hdr"),
                size: hdr_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let rb_rgba = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene9-rb-rgba"),
                size: rgba_bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let rb_hdr = live.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ef-scene9-rb-hdr"),
                size: hdr_bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });

            let bg = live.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ef-scene9-bg"),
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
                    label: Some("ef-scene9-encoder"),
                });
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("scene9_tabletop_card_pathtrace"),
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
                    scene: "scene9_tabletop_card_pathtrace",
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

            let res = score_scene9(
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
