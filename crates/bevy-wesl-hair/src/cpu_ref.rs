//! Deterministic CPU reference evaluators matching `hair_marschner_cards.wesl`.

use crate::uniforms::HairOpticalConfig;

const EPSILON_DENOM: f32 = 0.0001;

/// Output of [`evaluate_marschner_lobes`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarschnerLobeSample {
    /// Primary cuticle specular reflection lobe (`R`).
    pub lobe_r: f32,
    /// Transmitted forward-scatter lobe (`TT`).
    pub lobe_tt: f32,
    /// Secondary internal-bounce colored lobe (`TRT`).
    pub lobe_trt: f32,
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale3(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn sanitize_finite(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

fn sanitize_nonneg(x: f32) -> f32 {
    if x.is_finite() { x.max(0.0) } else { 0.0 }
}

fn safe_normalize_or_up(v: [f32; 3]) -> [f32; 3] {
    let len_sq = dot3(v, v);
    if !len_sq.is_finite() || len_sq <= EPSILON_DENOM {
        return [0.0, 1.0, 0.0];
    }
    scale3(v, len_sq.sqrt().recip())
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if !edge0.is_finite() || !edge1.is_finite() || !x.is_finite() {
        return 0.0;
    }
    let denom = (edge1 - edge0).max(1.0e-6);
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Shift hair tangent vector along the surface normal (`shift_tangent` in WGSL).
#[must_use]
pub fn shift_tangent(tangent: [f32; 3], normal: [f32; 3], shift: f32) -> [f32; 3] {
    safe_normalize_or_up(add3(tangent, scale3(normal, sanitize_finite(shift))))
}

/// Kajiya-Kay anisotropic highlight lobe (`sin(T, H)^exponent`).
#[must_use]
pub fn kajiya_kay_lobe(tangent: [f32; 3], half_vec: [f32; 3], exponent: f32) -> f32 {
    let t_dot_h = dot3(tangent, half_vec);
    if !t_dot_h.is_finite() {
        return 0.0;
    }
    let clamped = t_dot_h.clamp(-1.0, 1.0);
    let sin_th = (1.0 - clamped * clamped).max(0.0).sqrt();
    let exp = if exponent.is_finite() {
        exponent.clamp(1.0, 512.0)
    } else {
        1.0
    };
    sin_th.powf(exp)
}

/// Longitudinal Gaussian envelope matching `longitudinal_gaussian` in WGSL.
#[must_use]
pub fn longitudinal_gaussian(sin_theta_h: f32, shift: f32, width: f32) -> f32 {
    if !sin_theta_h.is_finite() || !shift.is_finite() || !width.is_finite() {
        return 0.0;
    }
    let safe_w = width.max(0.02);
    let x = (sin_theta_h - shift) / safe_w;
    (-0.5 * x * x).exp()
}

/// Local surface frame and view/light vectors for CPU hair shading parity helpers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HairShadeFrame {
    /// Strand/card tangent direction (root to tip).
    pub tangent: [f32; 3],
    /// Surface normal direction.
    pub normal: [f32; 3],
    /// Direction pointing toward the key light.
    pub light_dir: [f32; 3],
    /// Direction pointing toward the camera.
    pub view_dir: [f32; 3],
}

/// Deterministic CPU parity evaluator for `eval_marschner_lobes`.
#[must_use]
pub fn evaluate_marschner_lobes(
    frame: &HairShadeFrame,
    cfg: &HairOpticalConfig,
    shift_jitter: f32,
) -> MarschnerLobeSample {
    let t = safe_normalize_or_up(frame.tangent);
    let n = safe_normalize_or_up(frame.normal);
    let l = safe_normalize_or_up(frame.light_dir);
    let v = safe_normalize_or_up(frame.view_dir);
    let h = safe_normalize_or_up(add3(l, v));
    let jitter = sanitize_finite(shift_jitter);
    let tilt = sanitize_finite(cfg.cuticle_tilt_rad);

    let t_r = shift_tangent(t, n, sanitize_finite(cfg.r_shift) + jitter - tilt);
    let spec_r = kajiya_kay_lobe(t_r, h, cfg.r_exponent);
    let g_r = longitudinal_gaussian(dot3(t_r, h), -tilt * 0.5, 0.24);
    let lobe_r = sanitize_nonneg(cfg.r_scale) * spec_r * (0.45 + 0.55 * g_r);

    let back_scatter = sanitize_finite(dot3(v, scale3(l, -1.0))).clamp(0.0, 1.0);
    let t_tt = shift_tangent(t, n, tilt * 0.5 + jitter * 0.5);
    let tt_half = safe_normalize_or_up(add3(l, scale3(v, 0.35)));
    let tt_long = kajiya_kay_lobe(t_tt, tt_half, cfg.tt_exponent);
    let tt_phase = (0.15 + 0.85 * back_scatter).clamp(0.0, 1.0).powf(2.2);
    let lobe_tt = sanitize_nonneg(cfg.tt_scale) * tt_long * tt_phase;

    let t_trt = shift_tangent(
        t,
        n,
        sanitize_finite(cfg.trt_shift) + jitter * 1.35 + 1.5 * tilt,
    );
    let spec_trt = kajiya_kay_lobe(t_trt, h, cfg.trt_exponent);
    let g_trt = longitudinal_gaussian(dot3(t_trt, h), tilt * 0.75, 0.34);
    let lobe_trt = sanitize_nonneg(cfg.trt_scale) * spec_trt * (0.40 + 0.60 * g_trt);

    MarschnerLobeSample {
        lobe_r,
        lobe_tt,
        lobe_trt,
    }
}

/// Deterministic CPU parity evaluator for `@if(ANGEL_RING)` `eval_angel_ring`.
#[must_use]
pub fn evaluate_angel_ring(
    frame: &HairShadeFrame,
    root_to_tip: f32,
    cfg: &HairOpticalConfig,
    shift_jitter: f32,
    enabled: bool,
) -> f32 {
    if !enabled {
        return 0.0;
    }
    let t = safe_normalize_or_up(frame.tangent);
    let n = safe_normalize_or_up(frame.normal);
    let l = safe_normalize_or_up(frame.light_dir);
    let v = safe_normalize_or_up(frame.view_dir);
    let h = safe_normalize_or_up(add3(l, v));

    let t_ring = shift_tangent(
        t,
        n,
        sanitize_finite(cfg.angel_ring_shift) + sanitize_finite(shift_jitter) * 0.4,
    );
    let t_dot_h = sanitize_finite(dot3(t_ring, h)).clamp(-1.0, 1.0);
    let sin_th = (1.0 - t_dot_h * t_dot_h).max(0.0).sqrt();
    let exp = if cfg.angel_ring_exponent.is_finite() {
        cfg.angel_ring_exponent.clamp(1.0, 512.0)
    } else {
        1.0
    };
    let sharp_band = sin_th.powf(exp);

    let n_dot_v = sanitize_finite(dot3(n, v)).abs().clamp(0.0, 1.0);
    let crown_mask =
        smoothstep(0.06, 0.28, root_to_tip) * (1.0 - smoothstep(0.68, 0.96, root_to_tip));
    let wrap = if cfg.angel_ring_wrap.is_finite() {
        cfg.angel_ring_wrap.clamp(0.05, 1.0)
    } else {
        0.5
    };
    let view_wrap = mix_f32(0.35, 1.0, smoothstep(0.0, wrap, n_dot_v));
    let ring_step = smoothstep(0.18, 0.72, sharp_band);
    sanitize_nonneg(cfg.angel_ring_intensity) * ring_step * crown_mask * view_wrap
}

/// Deterministic CPU parity evaluator for `@if(WEBGL2_LDR)` `apply_hair_tone_clamp`.
///
/// Preserves chromaticity ratios while guaranteeing peak channel `<= 1.0` when `ldr_enabled` is true.
#[must_use]
pub fn apply_hair_tone_clamp(rgb: [f32; 3], shoulder: f32, ldr_enabled: bool) -> [f32; 3] {
    let c = [
        sanitize_nonneg(rgb[0]),
        sanitize_nonneg(rgb[1]),
        sanitize_nonneg(rgb[2]),
    ];
    if !ldr_enabled {
        return c;
    }
    let limit = if shoulder.is_finite() {
        shoulder.clamp(0.1, 1.0)
    } else {
        1.0
    };
    let peak = c[0].max(c[1]).max(c[2]);
    if peak <= limit {
        return c;
    }
    let compressed = limit * (peak / (peak + 0.5 * limit));
    let final_peak = compressed.min(1.0);
    let scale = final_peak / peak.max(EPSILON_DENOM);
    [c[0] * scale, c[1] * scale, c[2] * scale]
}
