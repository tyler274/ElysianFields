//! Deterministic CPU reference parity evaluators matching the three WESL shaders.

use crate::uniforms::{PuddleOpticalConfig, WeatherFxOpticalConfig, WetnessOpticalConfig};

const EPSILON_DENOM: f32 = 0.0001;
const MATH_PI: f32 = std::f32::consts::PI;
const MATH_TAU: f32 = std::f32::consts::TAU;

/// Output of [`evaluate_rivulet_sample`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RivuletSample {
    /// Animated droplet bead mask (`[0.0, 1.0]`).
    pub droplet: f32,
    /// Trailing low-roughness wake mask (`[0.0, 1.0]`).
    pub wake: f32,
    /// Horizontal droplet normal slope.
    pub slope_u: f32,
    /// Vertical droplet normal slope.
    pub slope_v: f32,
}

/// Output of [`evaluate_porous_wet_fabric`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PorousWetSample {
    /// Darkened, saturation-boosted linear diffuse albedo.
    pub wet_albedo: [f32; 3],
    /// Luminance ratio (`wet_lum / dry_lum`).
    pub luminance_ratio: f32,
    /// Chroma deviation ratio (`wet_chroma / dry_chroma`).
    pub chroma_ratio: f32,
    /// Soft damp grazing sheen energy.
    pub damp_sheen: f32,
    /// Sheer transmission boost hook compatible with `bevy-wesl-hosiery`.
    pub sheer_boost: f32,
}

/// Output of [`evaluate_puddle_ripple`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PuddleRippleSample {
    /// Height-based puddle coverage mask (`[0.0, 1.0]`).
    pub puddle_mask: f32,
    /// Perturbed surface normal from concentric Voronoi raindrop ripples.
    pub ripple_normal: [f32; 3],
    /// Lagarde wet cobblestone diffuse multiplier.
    pub cobble_dark_scale: f32,
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn scale3(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn clamp_finite(value: f32, lo: f32, hi: f32) -> f32 {
    if value.is_nan() {
        lo
    } else if value >= hi {
        hi
    } else if value <= lo {
        lo
    } else {
        value
    }
}

#[inline]
fn non_neg_finite(value: f32) -> f32 {
    if value.is_nan() || value <= 0.0 {
        0.0
    } else if value.is_infinite() {
        f32::MAX
    } else {
        value
    }
}

#[inline]
fn sanitize_coord(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-10_000.0, 10_000.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_color(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0e6)
    } else if value.is_infinite() && value.is_sign_positive() {
        1.0e6
    } else {
        0.0
    }
}

fn safe_normalize_or_up(v: [f32; 3]) -> [f32; 3] {
    let len_sq = dot3(v, v);
    if !len_sq.is_finite() || len_sq <= EPSILON_DENOM {
        return [0.0, 1.0, 0.0];
    }
    scale3(v, len_sq.sqrt().recip())
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = (edge1 - edge0).max(1.0e-6);
    let t = clamp_finite((x - edge0) / denom, 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn fract_f32(x: f32) -> f32 {
    x - x.floor()
}

fn hash11(x: f32) -> f32 {
    fract_f32((x * 127.1 + 311.7).sin() * 43_758.547)
}

fn hash21(p: [f32; 2]) -> f32 {
    let qx = fract_f32(p[0] * 123.34);
    let qy = fract_f32(p[1] * 456.21);
    let d = qx * (qx + 45.32) + qy * (qy + 45.32);
    fract_f32((qx + d) * (qy + d))
}

fn hash22(p: [f32; 2]) -> [f32; 2] {
    let px = p[0] * 127.1 + p[1] * 311.7;
    let py = p[0] * 269.5 + p[1] * 183.3;
    [
        fract_f32(px.sin() * 43_758.547),
        fract_f32(py.sin() * 43_758.547),
    ]
}

fn luminance(rgb: [f32; 3]) -> f32 {
    rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722
}

fn schlick_fresnel(cos_theta: f32, f0: f32) -> f32 {
    let safe_f0 = clamp_finite(f0, 0.0, 1.0);
    let m = clamp_finite(1.0 - cos_theta, 0.0, 1.0);
    safe_f0 + (1.0 - safe_f0) * m.powi(5)
}

fn ggx_distribution(n_dot_h: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let denom = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    a2 / (MATH_PI * denom * denom).max(EPSILON_DENOM)
}

/// Convert dielectric index of refraction to normal-incidence Schlick `F0`.
///
/// For water (`IOR = 1.333`), returns approximately `0.02037`.
#[must_use]
pub fn ior_to_f0(ior: f32) -> f32 {
    let safe_ior = clamp_finite(ior, 1.0, 2.5);
    let r = (safe_ior - 1.0) / (safe_ior + 1.0);
    r * r
}

/// Project gravity onto the surface tangent plane (`normalize(g - dot(g, N) * N)`).
#[must_use]
pub fn project_gravity_tangent(normal: [f32; 3], gravity: [f32; 3]) -> [f32; 3] {
    let n = safe_normalize_or_up(normal);
    let g = safe_normalize_or_up(gravity);
    let proj = sub3(g, scale3(n, dot3(g, n)));
    let len_sq = dot3(proj, proj);
    if len_sq <= EPSILON_DENOM {
        return [0.0, -1.0, 0.0];
    }
    scale3(proj, len_sq.sqrt().recip())
}

/// Anime-face-preserving wetness mask suppressing harsh clearcoat on the face.
#[must_use]
pub fn evaluate_face_wetness_mask(raw_wetness: f32, face_region: f32, suppression: f32) -> f32 {
    let w = clamp_finite(raw_wetness, 0.0, 1.0);
    let face = clamp_finite(face_region, 0.0, 1.0);
    let sup = clamp_finite(suppression, 0.0, 1.0);
    w * clamp_finite(1.0 - face * sup, 0.0, 1.0)
}

/// Anatomical water pooling mask for clavicle hollows and cleavage channel.
#[must_use]
pub fn evaluate_concavity_pool(
    clavicle_mask: f32,
    cleavage_mask: f32,
    cfg: &WetnessOpticalConfig,
) -> f32 {
    let clav = clamp_finite(clavicle_mask, 0.0, 1.0) * non_neg_finite(cfg.clavicle_pool_strength);
    let cleav =
        clamp_finite(cleavage_mask, 0.0, 1.0) * non_neg_finite(cfg.cleavage_channel_strength);
    clamp_finite(clav + cleav, 0.0, 1.0)
}

/// Deterministic CPU parity evaluator for `eval_rivulet_field`.
#[must_use]
pub fn evaluate_rivulet_sample(
    uv: [f32; 2],
    normal: [f32; 3],
    tangent: [f32; 3],
    time_secs: f32,
    wetness: f32,
    cfg: &WetnessOpticalConfig,
) -> RivuletSample {
    let speed = clamp_finite(cfg.rivulet_speed, 0.0, 64.0);
    let density = clamp_finite(cfg.rivulet_density, 1.0, 256.0);
    let droplet_size = clamp_finite(cfg.droplet_size, 0.05, 0.48);
    let g_strength = clamp_finite(cfg.gravity_strength, 0.0, 2.0);
    let u = sanitize_coord(uv[0]);
    let v = sanitize_coord(uv[1]);
    let t_sec = sanitize_coord(time_secs);
    let w = clamp_finite(wetness, 0.0, 1.0);
    let n = safe_normalize_or_up(normal);
    let t = safe_normalize_or_up(tangent);
    let g_tan = project_gravity_tangent(n, cfg.gravity_dir);
    let b_tan = safe_normalize_or_up(cross3(n, t));

    let flow_u = dot3(g_tan, t);
    let flow_v = dot3(g_tan, b_tan);
    let down_coord = v * (0.65 + 0.35 * flow_v.abs()) + u * flow_u * 0.35;
    let lane_coord = u * density + v * flow_u * 0.5;

    let lane_id = lane_coord.floor();
    let lane_phase = hash21([lane_id, 7.13]);
    let lane_local_x = fract_f32(lane_coord) - 0.5;
    let meander = (down_coord * 14.0 + lane_phase * MATH_TAU).sin() * 0.14;
    let dx = lane_local_x - meander;

    let scroll = down_coord * (density * 0.45)
        - t_sec * speed * (0.55 + 0.45 * lane_phase) * g_strength.max(0.2)
        + lane_phase * 5.0;
    let cell_y = fract_f32(scroll);
    let dy = cell_y - 0.72;

    let head_dist = (dx * dx + (dy * 1.45) * (dy * 1.45)).sqrt();
    let head = 1.0 - smoothstep(droplet_size * 0.35, droplet_size, head_dist);
    let trail_width = droplet_size * 0.42;
    let trail_len = 1.0 - smoothstep(0.05, 0.72, (0.72 - cell_y).max(0.0));
    let trail_active = if cell_y < 0.72 { 1.0 } else { 0.0 };
    let wake = (1.0 - smoothstep(0.0, trail_width, dx.abs())) * trail_len * trail_active;

    let gate = smoothstep(0.12, 0.78, w);
    RivuletSample {
        droplet: head * gate,
        wake: wake * gate,
        slope_u: clamp_finite(-dx * head * 3.2, -1.0, 1.0),
        slope_v: clamp_finite(-dy * head * 3.2, -1.0, 1.0),
    }
}

/// Continuous neckline drip handoff transferring upper-skin rivulet outflow into garment wicking.
#[must_use]
pub fn evaluate_neckline_drip_transfer(
    uv_v: f32,
    upper_rivulet_flow: f32,
    cfg: &WetnessOpticalConfig,
) -> f32 {
    let band = clamp_finite(cfg.handoff_band, 0.02, 1.0);
    let gain = clamp_finite(cfg.neckline_drip_handoff, 0.0, 8.0);
    let v = clamp_finite(uv_v, 0.0, 1.0);
    let flow = clamp_finite(upper_rivulet_flow, 0.0, 4.0);
    let neck_v = clamp_finite(cfg.neckline_v, 0.0, 1.0);
    let below_neck = smoothstep(neck_v - band, neck_v + band * 0.25, v);
    let wick_decay = (-(v - neck_v).max(0.0) / (band * 2.8).max(0.04)).exp();
    clamp_finite(flow * gain * below_neck * wick_decay, 0.0, 1.0)
}

/// Evaluate Lagarde porosity-aware wet fabric darkening, saturation boost, damp sheen,
/// and optional sheer transmission boost hook.
#[must_use]
pub fn evaluate_porous_wet_fabric(
    base_rgb: [f32; 3],
    wetness: f32,
    drip_in: f32,
    n_dot_v: f32,
    cfg: &WetnessOpticalConfig,
) -> PorousWetSample {
    let base = [
        sanitize_color(base_rgb[0]),
        sanitize_color(base_rgb[1]),
        sanitize_color(base_rgb[2]),
    ];
    let porosity = clamp_finite(cfg.porosity, 0.0, 1.0);
    let dark_floor = clamp_finite(cfg.darkening_floor, 0.12, 1.0);
    let local_w = clamp_finite(
        clamp_finite(wetness, 0.0, 1.0) + clamp_finite(drip_in, 0.0, 1.0) * 0.55,
        0.0,
        1.0,
    );

    let dark_scale = mix_f32(1.0, dark_floor, local_w * porosity);
    let sat_factor = 1.0 + clamp_finite(cfg.saturation_boost, 0.0, 4.0) * local_w * porosity;

    let dry_lum = luminance(base);
    let boosted = [
        (dry_lum + (base[0] - dry_lum) * sat_factor).max(0.0),
        (dry_lum + (base[1] - dry_lum) * sat_factor).max(0.0),
        (dry_lum + (base[2] - dry_lum) * sat_factor).max(0.0),
    ];
    let wet_albedo = [
        boosted[0] * dark_scale,
        boosted[1] * dark_scale,
        boosted[2] * dark_scale,
    ];
    let wet_lum = luminance(wet_albedo);

    let dry_chroma = (base[0] - dry_lum)
        .abs()
        .max((base[1] - dry_lum).abs())
        .max((base[2] - dry_lum).abs());
    let wet_chroma_norm = if dark_scale > EPSILON_DENOM {
        (wet_albedo[0] / dark_scale - wet_lum / dark_scale)
            .abs()
            .max((wet_albedo[1] / dark_scale - wet_lum / dark_scale).abs())
            .max((wet_albedo[2] / dark_scale - wet_lum / dark_scale).abs())
    } else {
        0.0
    };

    let grazing = clamp_finite(1.0 - clamp_finite(n_dot_v.abs(), 0.05, 1.0), 0.0, 1.0).powf(2.4);
    let damp_sheen =
        grazing * clamp_finite(cfg.damp_sheen_strength, 0.0, 8.0) * (0.25 + 0.75 * local_w);
    let sheer_boost = clamp_finite(cfg.sheer_transmission_boost, 0.0, 1.0) * local_w * porosity;

    PorousWetSample {
        wet_albedo,
        luminance_ratio: wet_lum / dry_lum.max(EPSILON_DENOM),
        chroma_ratio: wet_chroma_norm / dry_chroma.max(EPSILON_DENOM),
        damp_sheen,
        sheer_boost,
    }
}

/// Evaluate skin clearcoat specular energy lift between dry and wet states.
#[must_use]
pub fn evaluate_clearcoat_energy(
    n_dot_v: f32,
    n_dot_h: f32,
    wetness: f32,
    pool_mask: f32,
    cfg: &WetnessOpticalConfig,
) -> f32 {
    let w = clamp_finite(wetness, 0.0, 1.0);
    let pool = clamp_finite(pool_mask, 0.0, 1.0);
    let film = clamp_finite(w * (0.65 + 0.35 * pool), 0.0, 1.0);
    let base_rough = clamp_finite(cfg.film_roughness, 0.035, 0.9);
    let eff_rough = clamp_finite(mix_f32(0.68, base_rough, film), 0.025, 0.9);
    let alpha = eff_rough * eff_rough;
    let f0 = ior_to_f0(cfg.clearcoat_ior);
    let fresnel = schlick_fresnel(clamp_finite(n_dot_v.abs(), 0.04, 1.0), f0);
    let ndf = ggx_distribution(clamp_finite(n_dot_h, 0.0, 1.0), alpha);
    non_neg_finite(
        ndf * fresnel
            * film
            * (0.55 + 0.45 * clamp_finite(cfg.film_thickness, 0.0, 4.0) + 0.35 * pool),
    )
}

/// Evaluate wet satin vertical boning specular rib intensity across `uv_x`.
#[must_use]
pub fn evaluate_satin_boning_specular(
    uv_x: f32,
    n_dot_v: f32,
    n_dot_h: f32,
    wetness: f32,
    cfg: &WetnessOpticalConfig,
) -> f32 {
    let rib_freq = clamp_finite(cfg.boning_rib_freq, 1.0, 128.0);
    let rib_wave = (clamp_finite(uv_x, -1000.0, 1000.0) * rib_freq * MATH_TAU).cos();
    let rib_mask = clamp_finite(0.5 + 0.5 * rib_wave, 0.0, 1.0).powf(clamp_finite(
        cfg.seam_sharpness,
        1.0,
        32.0,
    ));
    let local_w = clamp_finite(wetness, 0.0, 1.0);
    let boning_r = clamp_finite(cfg.boning_roughness, 0.02, 0.6);
    let eff_rough = clamp_finite(
        mix_f32(boning_r * 1.65, boning_r * 0.62, local_w),
        0.02,
        0.6,
    );
    let f0 = ior_to_f0(cfg.clearcoat_ior).max(0.04);
    let fresnel = schlick_fresnel(clamp_finite(n_dot_v.abs(), 0.04, 1.0), f0);
    let ndf = ggx_distribution(clamp_finite(n_dot_h, 0.0, 1.0), eff_rough * eff_rough);
    non_neg_finite(
        ndf * fresnel
            * clamp_finite(cfg.boning_spec_intensity, 0.0, 16.0)
            * (0.35 + 1.35 * rib_mask)
            * (0.30 + 0.70 * local_w),
    )
}

/// Deterministic CPU parity evaluator for height-based puddle masking and Voronoi ripples.
#[must_use]
pub fn evaluate_puddle_ripple(
    uv: [f32; 2],
    cobble_height: f32,
    time_secs: f32,
    ripples_enabled: bool,
    cfg: &PuddleOpticalConfig,
) -> PuddleRippleSample {
    let edge_soft = clamp_finite(cfg.puddle_edge_softness, 0.01, 1.0);
    let threshold = clamp_finite(cfg.puddle_height_threshold, 0.0, 1.0);
    let wetness = clamp_finite(cfg.wetness, 0.0, 1.0);
    let height = clamp_finite(cobble_height, 0.0, 1.0);
    let puddle_mask = (1.0 - smoothstep(threshold - edge_soft, threshold + edge_soft, height))
        * smoothstep(0.08, 0.65, wetness);
    let cobble_dark_scale = mix_f32(
        1.0,
        0.34,
        wetness * clamp_finite(cfg.cobble_porosity, 0.0, 1.0),
    );

    if !ripples_enabled {
        return PuddleRippleSample {
            puddle_mask,
            ripple_normal: [0.0, 1.0, 0.0],
            cobble_dark_scale,
        };
    }

    let freq = clamp_finite(cfg.ripple_freq, 1.0, 128.0);
    let speed = clamp_finite(cfg.ripple_speed, 0.0, 64.0);
    let amp = clamp_finite(cfg.ripple_amp, 0.0, 1.0);
    let u = sanitize_coord(uv[0]);
    let v = sanitize_coord(uv[1]);
    let t_sec = sanitize_coord(time_secs);
    let px = u * freq;
    let py = v * freq;
    let base_x = px.floor();
    let base_y = py.floor();
    let frac_x = fract_f32(px);
    let frac_y = fract_f32(py);

    let mut acc_x = 0.0_f32;
    let mut acc_y = 0.0_f32;
    for oy in -1..=1 {
        for ox in -1..=1 {
            let nx = ox as f32;
            let ny = oy as f32;
            let rnd = hash22([base_x + nx, base_y + ny]);
            let cx = nx + 0.15 + 0.70 * rnd[0];
            let cy = ny + 0.15 + 0.70 * rnd[1];
            let dx = frac_x - cx;
            let dy = frac_y - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let phase = fract_f32(t_sec * speed * (0.65 + 0.55 * rnd[0]) + rnd[1]);
            let ring_r = phase * 0.85;
            let band = dist - ring_r;
            let env = (1.0 - phase) * (-band * band * 95.0).exp();
            let wave = (band * 46.0).cos() * env;
            let inv_d = dist.max(0.02).recip();
            acc_x += dx * inv_d * wave;
            acc_y += dy * inv_d * wave;
        }
    }

    let scale = amp * puddle_mask * 0.45;
    let ripple_normal = safe_normalize_or_up([-acc_x * scale, 1.0, -acc_y * scale]);
    PuddleRippleSample {
        puddle_mask,
        ripple_normal,
        cobble_dark_scale,
    }
}

/// Deterministic CPU parity evaluator for rain streaks vs branching lightning bolt emissive.
#[must_use]
pub fn evaluate_weather_fx_sample(
    uv: [f32; 2],
    seed: f32,
    time_secs: f32,
    is_lightning: bool,
    cfg: &WeatherFxOpticalConfig,
) -> [f32; 4] {
    let intensity = sanitize_color(cfg.emissive_intensity);
    let tint = [
        sanitize_color(cfg.tint[0]),
        sanitize_color(cfg.tint[1]),
        sanitize_color(cfg.tint[2]),
    ];
    let u = sanitize_coord(uv[0]);
    let v = sanitize_coord(uv[1]);
    let safe_seed = sanitize_coord(seed);
    let t_sec = sanitize_coord(time_secs);

    if is_lightning {
        let softness = clamp_finite(cfg.streak_softness, 0.02, 4.0);
        let tick = (t_sec * 20.0).floor();
        let spine = 0.5
            + (v * 16.0 + safe_seed * 9.0 + tick * 2.1).sin() * 0.11
            + (v * 37.0 - safe_seed * 13.0).sin() * 0.05;
        let dist_main = (u - spine).abs();

        let branch_t = clamp_finite((v - 0.32) / 0.55, 0.0, 1.0);
        let branch_spine = spine + branch_t * 0.28 + (v * 29.0 + safe_seed * 5.0).sin() * 0.03;
        let branch_gate = if v > 0.32 { 1.0 } else { 0.0 };
        let dist_branch = (u - branch_spine).abs();

        let core_main = (-(dist_main * dist_main) / (softness * softness * 0.06).max(0.0002)).exp();
        let corona_main = (-dist_main / (softness * 0.9).max(0.03)).exp();
        let core_branch = branch_gate
            * 0.65
            * (-(dist_branch * dist_branch) / (softness * softness * 0.10).max(0.0004)).exp();
        let corona_branch = branch_gate * 0.45 * (-dist_branch / (softness * 1.1).max(0.04)).exp();

        let env = smoothstep(0.0, 0.06, v) * (1.0 - smoothstep(0.92, 1.0, v));
        let flash = 0.25 + 0.75 * clamp_finite(cfg.bolt_flash_phase, 0.0, 1.0);
        let core = (core_main + core_branch) * env * flash;
        let corona = (corona_main + corona_branch) * env * flash;
        return [
            (core * 2.4 + tint[0] * corona * 1.35) * intensity,
            (core * 2.4 + tint[1] * corona * 1.35) * intensity,
            (core * 2.4 + tint[2] * corona * 1.35) * intensity,
            clamp_finite(core + corona * 0.7, 0.0, 1.0),
        ];
    }

    let softness = clamp_finite(cfg.streak_softness, 0.05, 4.0);
    let radial = (u - 0.5).abs() * 2.0;
    let cross_fade = 1.0 - smoothstep(0.0, clamp_finite(softness * 2.5, 0.15, 1.0), radial);
    let scroll = fract_f32(v - t_sec * (1.8 + 0.6 * hash11(safe_seed)) + hash11(safe_seed * 2.3));
    let head_fade = smoothstep(0.0, 0.22, scroll);
    let tail_fade = 1.0 - smoothstep(0.65, 1.0, scroll);
    let alpha = clamp_finite(
        cross_fade * head_fade * tail_fade * clamp_finite(cfg.rain_density, 0.0, 2.0).min(1.0),
        0.0,
        1.0,
    );
    [
        tint[0] * alpha * intensity,
        tint[1] * alpha * intensity,
        tint[2] * alpha * intensity,
        alpha,
    ]
}

/// Hue-preserving soft-shoulder WebGL2 LDR clamp keeping peak channel `<= 1.0`.
#[must_use]
pub fn apply_ldr_hue_preserving_clamp(rgb: [f32; 3], shoulder: f32, ldr_enabled: bool) -> [f32; 3] {
    let c = [
        non_neg_finite(rgb[0]),
        non_neg_finite(rgb[1]),
        non_neg_finite(rgb[2]),
    ];
    if !ldr_enabled {
        return c;
    }
    let limit = clamp_finite(shoulder, 0.1, 1.0);
    let peak = c[0].max(c[1]).max(c[2]);
    if peak <= limit {
        return c;
    }
    let compressed = limit * (peak / (peak + 0.5 * limit));
    let final_peak = compressed.min(1.0);
    let scale = final_peak / peak.max(EPSILON_DENOM);
    [c[0] * scale, c[1] * scale, c[2] * scale]
}
