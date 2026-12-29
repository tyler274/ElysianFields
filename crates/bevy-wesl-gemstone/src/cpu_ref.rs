//! Deterministic CPU reference math mirroring `shaders/gemstone_spectral_rt.wesl`
//! for parity testing, offline optics verification, and fallback evaluation.

use crate::uniforms::ConcaveMandrelDescriptor;

/// Lower wavelength bound in nanometers.
pub const SPECTRAL_LAMBDA_MIN_NM: f32 = 430.0;

/// Upper wavelength bound in nanometers.
pub const SPECTRAL_LAMBDA_MAX_NM: f32 = 680.0;

/// Ray-offset epsilon matching `constants::GEM_RAY_EPS`.
pub const GEM_RAY_EPS: f32 = 1.0e-4;

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn mul3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn clamp_finite(value: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        fallback
    }
}

#[inline]
fn finite_nonneg(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

fn safe_normalize_or_up(v: [f32; 3]) -> [f32; 3] {
    let len_sq = dot3(v, v);
    if !len_sq.is_finite() || len_sq <= 1.0e-4 {
        return [0.0, 1.0, 0.0];
    }
    mul3(v, 1.0 / len_sq.sqrt())
}

fn reflect3(i: [f32; 3], n: [f32; 3]) -> [f32; 3] {
    sub3(i, mul3(n, 2.0 * dot3(n, i)))
}

fn refract3(i: [f32; 3], n: [f32; 3], eta: f32) -> Option<[f32; 3]> {
    let ndoti = dot3(n, i);
    let k = 1.0 - eta * eta * (1.0 - ndoti * ndoti);
    if k < 0.0 {
        return None;
    }
    Some(sub3(mul3(i, eta), mul3(n, eta * ndoti + k.sqrt())))
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if !span.is_finite() || !x.is_finite() {
        return 0.0;
    }
    let denom = span.max(1.0e-6);
    let t = clamp_finite((x - edge0) / denom, 0.0, 1.0, 0.0);
    t * t * (3.0 - 2.0 * t)
}

/// Cauchy dispersion law `n(lambda) = b0 + b1 / (lambda_um * lambda_um)`.
#[must_use]
pub fn cauchy_ior(lambda_nm: f32, b0: f32, b1: f32) -> f32 {
    let safe_lambda = if lambda_nm.is_finite() {
        lambda_nm
    } else {
        550.0
    };
    let safe_b0 = if b0.is_finite() { b0 } else { 1.0 };
    let safe_b1 = if b1.is_finite() { b1.max(0.0) } else { 0.0 };
    let lambda_um = (safe_lambda * 0.001).max(0.2);
    let n = safe_b0 + safe_b1 / (lambda_um * lambda_um);
    if n.is_finite() { n.max(1.0) } else { 1.0 }
}

/// Stratified wavelength sample centers across `[430 nm, 680 nm]`.
#[must_use]
pub fn stratified_wavelengths(band_count: usize) -> Vec<f32> {
    let n = band_count.clamp(1, 32);
    let width = (SPECTRAL_LAMBDA_MAX_NM - SPECTRAL_LAMBDA_MIN_NM) / n as f32;
    (0..n)
        .map(|i| SPECTRAL_LAMBDA_MIN_NM + (i as f32 + 0.5) * width)
        .collect()
}

/// Dielectric critical angle in radians for `n_high -> n_low` (`pi/2` if `n_high <= n_low`).
#[must_use]
pub fn critical_angle_rad(n_high: f32, n_low: f32) -> f32 {
    if !n_high.is_finite() || !n_low.is_finite() {
        return core::f32::consts::FRAC_PI_2;
    }
    let hi = n_high.max(1.0);
    let lo = n_low.max(1.0);
    if hi <= lo {
        return core::f32::consts::FRAC_PI_2;
    }
    (lo / hi).clamp(0.0, 1.0).asin()
}

/// Exact unpolarized dielectric Fresnel reflectance (average of s- and p-polarization).
#[must_use]
pub fn fresnel_exact_dielectric(cos_i: f32, n1: f32, n2: f32) -> f32 {
    let c_i = clamp_finite(cos_i.abs(), 0.0, 1.0, 1.0);
    let safe_n1 = if n1.is_finite() { n1.max(1.0) } else { 1.0 };
    let safe_n2 = if n2.is_finite() { n2.max(1.0) } else { 1.0 };
    let eta = safe_n1 / safe_n2;
    let sin2_t = eta * eta * (1.0 - c_i * c_i).max(0.0);
    if !sin2_t.is_finite() || sin2_t >= 1.0 {
        return 1.0;
    }
    let c_t = (1.0 - sin2_t).max(0.0).sqrt();
    let rs = (safe_n1 * c_i - safe_n2 * c_t) / (safe_n1 * c_i + safe_n2 * c_t).max(1.0e-4);
    let rp = (safe_n1 * c_t - safe_n2 * c_i) / (safe_n1 * c_t + safe_n2 * c_i).max(1.0e-4);
    clamp_finite(0.5 * (rs * rs + rp * rp), 0.0, 1.0, 1.0)
}

/// Schlick dielectric Fresnel fast-path with TIR support.
#[must_use]
pub fn fresnel_schlick_dielectric(cos_i: f32, n1: f32, n2: f32) -> f32 {
    let c_i = clamp_finite(cos_i.abs(), 0.0, 1.0, 1.0);
    let safe_n1 = if n1.is_finite() { n1.max(1.0) } else { 1.0 };
    let safe_n2 = if n2.is_finite() { n2.max(1.0) } else { 1.0 };
    let eta = safe_n1 / safe_n2;
    let sin2_t = eta * eta * (1.0 - c_i * c_i).max(0.0);
    if !sin2_t.is_finite() || sin2_t >= 1.0 {
        return 1.0;
    }
    let cos_x = if eta > 1.0 {
        (1.0 - sin2_t).max(0.0).sqrt()
    } else {
        c_i
    };
    let r_num = (eta - 1.0) / (eta + 1.0).max(1.0e-4);
    let f0 = r_num * r_num;
    let m = clamp_finite(1.0 - cos_x, 0.0, 1.0, 0.0);
    let m2 = m * m;
    clamp_finite(f0 + (1.0 - f0) * m2 * m2 * m, 0.0, 1.0, 1.0)
}

/// Analytic piecewise-Gaussian CIE 1931 color matching approximation.
#[must_use]
pub fn cie_xyz_weight(lambda_nm: f32) -> [f32; 3] {
    let tx1 = (lambda_nm - 442.0) * if lambda_nm < 442.0 { 0.0624 } else { 0.0374 };
    let tx2 = (lambda_nm - 599.8) * if lambda_nm < 599.8 { 0.0264 } else { 0.0323 };
    let tx3 = (lambda_nm - 501.1) * if lambda_nm < 501.1 { 0.0490 } else { 0.0382 };
    let x = 0.362 * (-0.5 * tx1 * tx1).exp() + 1.056 * (-0.5 * tx2 * tx2).exp()
        - 0.065 * (-0.5 * tx3 * tx3).exp();

    let ty1 = (lambda_nm - 568.8) * if lambda_nm < 568.8 { 0.0213 } else { 0.0247 };
    let ty2 = (lambda_nm - 530.9) * if lambda_nm < 530.9 { 0.0613 } else { 0.0322 };
    let y = 0.821 * (-0.5 * ty1 * ty1).exp() + 0.286 * (-0.5 * ty2 * ty2).exp();

    let tz1 = (lambda_nm - 437.0) * if lambda_nm < 437.0 { 0.0845 } else { 0.0278 };
    let tz2 = (lambda_nm - 459.0) * if lambda_nm < 459.0 { 0.0385 } else { 0.0725 };
    let z = 1.217 * (-0.5 * tz1 * tz1).exp() + 0.681 * (-0.5 * tz2 * tz2).exp();

    [x.max(0.0), y.max(0.0), z.max(0.0)]
}

/// Convert CIE XYZ tristimulus values to linear sRGB (D65 primaries, non-negative finite clamp).
#[must_use]
pub fn xyz_to_linear_srgb(xyz: [f32; 3]) -> [f32; 3] {
    let x = finite_nonneg(xyz[0]);
    let y = finite_nonneg(xyz[1]);
    let z = finite_nonneg(xyz[2]);
    [
        finite_nonneg(3.2406 * x - 1.5372 * y - 0.4986 * z),
        finite_nonneg(-0.9689 * x + 1.8758 * y + 0.0415 * z),
        finite_nonneg(0.0557 * x - 0.2040 * y + 1.0570 * z),
    ]
}

/// Interpolate a spectral absorption coefficient from RGB channels across `[430 nm, 680 nm]`.
#[must_use]
pub fn spectral_absorption_coeff(lambda_nm: f32, rgb_coeff: [f32; 3]) -> f32 {
    let safe_lambda = clamp_finite(
        lambda_nm,
        SPECTRAL_LAMBDA_MIN_NM,
        SPECTRAL_LAMBDA_MAX_NM,
        550.0,
    );
    let r = finite_nonneg(rgb_coeff[0]);
    let g = finite_nonneg(rgb_coeff[1]);
    let b = finite_nonneg(rgb_coeff[2]);
    let t = ((safe_lambda - SPECTRAL_LAMBDA_MIN_NM) / 250.0).clamp(0.0, 1.0);
    let w_b = (1.0 - t * 2.0).max(0.0);
    let w_g = (1.0 - (t - 0.5).abs() * 2.0).max(0.0);
    let w_r = ((t - 0.5) * 2.0).max(0.0);
    let w_sum = (w_r + w_g + w_b).max(1.0e-4);
    finite_nonneg((r * w_r + g * w_g + b * w_b) / w_sum)
}

/// Blend ordinary and extraordinary absorption RGB values according to c-axis alignment.
#[must_use]
pub fn effective_absorption_rgb(
    dir: [f32; 3],
    c_axis: [f32; 3],
    ordinary_rgb: [f32; 3],
    pleochroic_rgb: [f32; 3],
    strength: f32,
) -> [f32; 3] {
    let cos_c = dot3(safe_normalize_or_up(dir), safe_normalize_or_up(c_axis)).abs();
    let blend = clamp_finite(strength, 0.0, 1.0, 0.0) * cos_c * cos_c;
    let o0 = finite_nonneg(ordinary_rgb[0]);
    let o1 = finite_nonneg(ordinary_rgb[1]);
    let o2 = finite_nonneg(ordinary_rgb[2]);
    let p0 = finite_nonneg(pleochroic_rgb[0]);
    let p1 = finite_nonneg(pleochroic_rgb[1]);
    let p2 = finite_nonneg(pleochroic_rgb[2]);
    [
        o0 + (p0 - o0) * blend,
        o1 + (p1 - o1) * blend,
        o2 + (p2 - o2) * blend,
    ]
}

/// Beer-Lambert transmittance `exp(-alpha * distance * path_scale)` clamped to `[0.0, 1.0]`.
#[must_use]
pub fn beer_lambert_transmittance(alpha: f32, distance: f32, path_scale: f32) -> f32 {
    let exponent = -finite_nonneg(alpha) * finite_nonneg(distance) * finite_nonneg(path_scale);
    if !exponent.is_finite() {
        return 0.0;
    }
    clamp_finite(exponent.exp(), 0.0, 1.0, 0.0)
}

/// Hue-preserving WebGL2 LDR tone clamp guaranteeing every channel `<= ldr_clamp <= 1.0`.
#[must_use]
pub fn clamp_ldr_hue_preserving(rgb: [f32; 3], ldr_clamp: f32) -> [f32; 3] {
    let c = [
        finite_nonneg(rgb[0]),
        finite_nonneg(rgb[1]),
        finite_nonneg(rgb[2]),
    ];
    let limit = clamp_finite(ldr_clamp, 0.05, 1.0, 1.0);
    let peak = c[0].max(c[1]).max(c[2]);
    if !peak.is_finite() {
        return [0.0; 3];
    }
    if peak <= limit {
        return c;
    }
    let scale = limit / peak.max(1.0e-6);
    [c[0] * scale, c[1] * scale, c[2] * scale]
}

/// Analytical convex half-space intersection result.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolyIntersection {
    /// Entry distance along ray (`<= t_exit`).
    pub t_enter: f32,
    /// Exit distance along ray (`> GEM_RAY_EPS`).
    pub t_exit: f32,
    /// Outward unit normal at entry plane.
    pub n_enter: [f32; 3],
    /// Outward unit normal at exit plane.
    pub n_exit: [f32; 3],
}

/// Intersect ray `ro + t * rd` with convex half-spaces `dot(n_i, p) <= d_i`.
#[must_use]
pub fn intersect_convex_polyhedron(
    ro: [f32; 3],
    rd: [f32; 3],
    planes: &[[f32; 4]],
) -> Option<PolyIntersection> {
    if planes.is_empty() || !ro.iter().all(|c| c.is_finite()) || !rd.iter().all(|c| c.is_finite()) {
        return None;
    }
    let mut t_enter = -1.0e20_f32;
    let mut t_exit = 1.0e20_f32;
    let mut n_enter = [0.0, 1.0, 0.0];
    let mut n_exit = [0.0, -1.0, 0.0];

    for plane in planes {
        if !plane[3].is_finite() {
            return None;
        }
        let n = safe_normalize_or_up([plane[0], plane[1], plane[2]]);
        let d = plane[3];
        let denom = dot3(n, rd);
        let dist = d - dot3(n, ro);
        if !denom.is_finite() || !dist.is_finite() {
            return None;
        }
        if denom.abs() < 1.0e-6 {
            if dist < 0.0 {
                return None;
            }
        } else {
            let t_plane = dist / denom;
            if !t_plane.is_finite() {
                return None;
            }
            if denom < 0.0 {
                if t_plane > t_enter {
                    t_enter = t_plane;
                    n_enter = n;
                }
            } else if t_plane < t_exit {
                t_exit = t_plane;
                n_exit = n;
            }
            if t_enter > t_exit {
                return None;
            }
        }
    }

    if t_exit > GEM_RAY_EPS {
        Some(PolyIntersection {
            t_enter,
            t_exit,
            n_enter,
            n_exit,
        })
    } else {
        None
    }
}

/// Intersect ray `ro + t * rd` with a capped cylindrical concave mandrel.
#[must_use]
pub fn intersect_capped_cylinder(
    ro: [f32; 3],
    rd: [f32; 3],
    mandrel: &ConcaveMandrelDescriptor,
) -> Option<(f32, [f32; 3])> {
    if !ro.iter().all(|c| c.is_finite())
        || !rd.iter().all(|c| c.is_finite())
        || !mandrel.origin.iter().all(|c| c.is_finite())
        || !mandrel.radius.is_finite()
        || !mandrel.half_length.is_finite()
    {
        return None;
    }
    let axis = safe_normalize_or_up(mandrel.axis);
    let radius = mandrel.radius.max(1.0e-4);
    let half_len = mandrel.half_length.max(1.0e-4);
    let oc = sub3(ro, mandrel.origin);
    let rd_dot_a = dot3(rd, axis);
    let oc_dot_a = dot3(oc, axis);
    let rd_perp = sub3(rd, mul3(axis, rd_dot_a));
    let oc_perp = sub3(oc, mul3(axis, oc_dot_a));
    let qa = dot3(rd_perp, rd_perp);
    if !qa.is_finite() || qa < 1.0e-6 {
        return None;
    }
    let qb = 2.0 * dot3(oc_perp, rd_perp);
    let qc = dot3(oc_perp, oc_perp) - radius * radius;
    let disc = qb * qb - 4.0 * qa * qc;
    if !disc.is_finite() || disc < 0.0 {
        return None;
    }
    let sqrt_d = disc.sqrt();
    let t0 = (-qb - sqrt_d) * (0.5 / qa);
    let t1 = (-qb + sqrt_d) * (0.5 / qa);
    if !t0.is_finite() || !t1.is_finite() {
        return None;
    }
    let h0 = dot3(sub3(add3(ro, mul3(rd, t0)), mandrel.origin), axis);
    let h1 = dot3(sub3(add3(ro, mul3(rd, t1)), mandrel.origin), axis);
    if !h0.is_finite() || !h1.is_finite() || (h0.abs() > half_len && h1.abs() > half_len) {
        return None;
    }
    let p0 = sub3(add3(ro, mul3(rd, t0)), mandrel.origin);
    let radial0 = sub3(p0, mul3(axis, h0));
    let outward_from_crystal = safe_normalize_or_up(radial0);
    Some((t0, outward_from_crystal))
}

/// Offline studio environment intensity matching `sample_gem_environment` in WGSL.
#[must_use]
pub fn sample_gem_environment(
    dir: [f32; 3],
    sun_dir: [f32; 3],
    sun_intensity: f32,
    roughness: f32,
) -> f32 {
    let d = safe_normalize_or_up(dir);
    let s = safe_normalize_or_up(sun_dir);
    let sharp = 96.0 + (12.0 - 96.0) * clamp_finite(roughness, 0.0, 1.0, 0.12);
    let overhead = dot3(d, s).max(0.0).powf(sharp) * finite_nonneg(sun_intensity);
    let softbox_a = smoothstep(
        0.55,
        0.92,
        dot3(d, safe_normalize_or_up([0.72, 0.62, 0.30])),
    ) * 2.1;
    let softbox_b = smoothstep(
        0.58,
        0.94,
        dot3(d, safe_normalize_or_up([-0.70, 0.52, -0.49])),
    ) * 1.6;
    let horizon_band =
        smoothstep(0.0, 0.25, 1.0 - d[1].abs()) * (0.28 + 0.18 * (d[2].atan2(d[0]) * 6.0).sin());
    let hemisphere = 0.06 + (0.52 - 0.06) * (d[1] * 0.5 + 0.5).clamp(0.0, 1.0);
    let contrast_ring = if d[1].abs() > 0.32 && d[1].abs() < 0.72 {
        1.15
    } else {
        0.18
    };
    (hemisphere + overhead + softbox_a + softbox_b + horizon_band * contrast_ring).max(0.02)
}

/// CPU spectral raytracer parameters mirroring the WGSL entry point.
#[derive(Debug, Clone, Copy)]
pub struct CpuTraceParams<'a> {
    /// Entry point on the gemstone boundary.
    pub entry_pos: [f32; 3],
    /// Incoming unit ray direction pointing into the crystal.
    pub view_dir: [f32; 3],
    /// Outward surface normal at entry point.
    pub entry_normal: [f32; 3],
    /// Convex half-space facet planes.
    pub planes: &'a [[f32; 4]],
    /// Optional concave cylindrical mandrels.
    pub mandrels: &'a [ConcaveMandrelDescriptor],
    /// Cauchy `B0`.
    pub b0: f32,
    /// Cauchy `B1`.
    pub b1: f32,
    /// Ambient medium refractive index.
    pub ambient_ior: f32,
    /// Ordinary-ray absorption RGB.
    pub absorption_rgb: [f32; 3],
    /// Extraordinary-ray pleochroic absorption RGB.
    pub pleochroic_rgb: [f32; 3],
    /// Pleochroism blend strength (`[0.0, 1.0]`).
    pub pleochroic_strength: f32,
    /// Optical c-axis direction vector.
    pub c_axis: [f32; 3],
    /// Absorption path scale multiplier.
    pub path_scale: f32,
    /// Key light direction vector.
    pub sun_dir: [f32; 3],
    /// Key light intensity.
    pub sun_intensity: f32,
    /// Studio environment roughness.
    pub roughness: f32,
    /// Maximum internal bounce count (`1..=12`).
    pub max_bounces: usize,
    /// Spectral band count (`6` Desktop / `3` WebGL2).
    pub band_count: usize,
    /// Use Schlick Fresnel approximation when `true`.
    pub use_schlick: bool,
    /// Enable pleochroism blend when `true`.
    pub enable_pleochroism: bool,
    /// Optional LDR clamp (`Some(limit)` clamps peak `<= limit`).
    pub ldr_clamp: Option<f32>,
}

/// Trace a single wavelength through the gemstone mirroring `trace_monochromatic_gem`.
#[must_use]
pub fn trace_monochromatic_gem(params: &CpuTraceParams<'_>, lambda_nm: f32) -> f32 {
    let n_env = clamp_finite(params.ambient_ior, 1.0, 4.0, 1.0);
    let n_gem = cauchy_ior(lambda_nm, params.b0, params.b1);
    let i_dir = safe_normalize_or_up(params.view_dir);
    let n_ext = safe_normalize_or_up(params.entry_normal);
    let cos_entry = dot3(mul3(i_dir, -1.0), n_ext).clamp(0.0, 1.0);
    let eval_f = |c: f32, n1: f32, n2: f32| {
        if params.use_schlick {
            fresnel_schlick_dielectric(c, n1, n2)
        } else {
            fresnel_exact_dielectric(c, n1, n2)
        }
    };
    let f_ext = eval_f(cos_entry, n_env, n_gem);
    let ext_refl = sample_gem_environment(
        reflect3(i_dir, n_ext),
        params.sun_dir,
        params.sun_intensity,
        params.roughness,
    ) * f_ext;

    let Some(refr_in) = refract3(i_dir, n_ext, n_env / n_gem) else {
        return ext_refl;
    };
    let mut ro = sub3(params.entry_pos, mul3(n_ext, GEM_RAY_EPS));
    let mut rd = safe_normalize_or_up(refr_in);
    let mut throughput = (1.0 - f_ext).max(0.0);
    let mut radiance = ext_refl;
    let eta_out = n_gem / n_env;

    for _ in 0..params.max_bounces.clamp(1, 12) {
        if throughput < 0.001 {
            break;
        }
        let Some(poly) = intersect_convex_polyhedron(ro, rd, params.planes) else {
            radiance += throughput
                * sample_gem_environment(
                    rd,
                    params.sun_dir,
                    params.sun_intensity,
                    params.roughness,
                );
            break;
        };
        let mut best_t = poly.t_exit;
        let mut best_n_out = poly.n_exit;
        for m in params.mandrels {
            if let Some((t_cyl, n_out)) = intersect_capped_cylinder(ro, rd, m)
                && t_cyl > GEM_RAY_EPS
                && t_cyl < best_t
            {
                best_t = t_cyl;
                best_n_out = n_out;
            }
        }

        let abs_rgb = if params.enable_pleochroism {
            effective_absorption_rgb(
                rd,
                params.c_axis,
                params.absorption_rgb,
                params.pleochroic_rgb,
                params.pleochroic_strength,
            )
        } else {
            params.absorption_rgb
        };
        let alpha = spectral_absorption_coeff(lambda_nm, abs_rgb);
        throughput *= beer_lambert_transmittance(alpha, best_t, params.path_scale);

        let hit_pos = add3(ro, mul3(rd, best_t.max(0.0)));
        let n_in = mul3(safe_normalize_or_up(best_n_out), -1.0);
        let cos_int = dot3(mul3(rd, -1.0), n_in).clamp(0.0, 1.0);
        let f_int = eval_f(cos_int, n_gem, n_env);
        let sin2_t = eta_out * eta_out * (1.0 - cos_int * cos_int).max(0.0);
        if sin2_t < 1.0
            && let Some(refr_out) = refract3(rd, n_in, eta_out)
        {
            radiance += throughput
                * (1.0 - f_int)
                * sample_gem_environment(
                    refr_out,
                    params.sun_dir,
                    params.sun_intensity,
                    params.roughness,
                );
        }
        rd = safe_normalize_or_up(reflect3(rd, n_in));
        ro = add3(hit_pos, mul3(n_in, GEM_RAY_EPS));
        throughput *= f_int;
    }

    finite_nonneg(radiance)
}

/// Trace stratified spectral bands and accumulate CIE XYZ into linear sRGB.
#[must_use]
pub fn trace_spectral_gem_rgb(params: &CpuTraceParams<'_>) -> [f32; 3] {
    let wavelengths = stratified_wavelengths(params.band_count);
    let mut xyz = [0.0_f32; 3];
    let mut white_y = 0.0_f32;
    for lambda_nm in wavelengths {
        let l = trace_monochromatic_gem(params, lambda_nm);
        let cmf = cie_xyz_weight(lambda_nm);
        xyz[0] += cmf[0] * l;
        xyz[1] += cmf[1] * l;
        xyz[2] += cmf[2] * l;
        white_y += cmf[1];
    }
    let inv_y = 1.0 / white_y.max(1.0e-4);
    let rgb = xyz_to_linear_srgb([xyz[0] * inv_y, xyz[1] * inv_y, xyz[2] * inv_y]);
    if let Some(limit) = params.ldr_clamp {
        clamp_ldr_hue_preserving(rgb, limit)
    } else {
        rgb
    }
}

/// Angular spectral dispersion spread (in radians) between `430 nm` and `680 nm`
/// for a ray entering at incidence angle `theta_i_rad` from `ambient_ior`.
#[must_use]
pub fn refraction_angular_spread_rad(theta_i_rad: f32, b0: f32, b1: f32, ambient_ior: f32) -> f32 {
    if !theta_i_rad.is_finite() {
        return 0.0;
    }
    let sin_i = clamp_finite(theta_i_rad.sin().abs(), 0.0, 1.0, 0.0);
    let n_env = if ambient_ior.is_finite() {
        ambient_ior.max(1.0)
    } else {
        1.0
    };
    let n_blue = cauchy_ior(SPECTRAL_LAMBDA_MIN_NM, b0, b1);
    let n_red = cauchy_ior(SPECTRAL_LAMBDA_MAX_NM, b0, b1);
    let theta_blue = clamp_finite(sin_i * n_env / n_blue, 0.0, 1.0, 0.0).asin();
    let theta_red = clamp_finite(sin_i * n_env / n_red, 0.0, 1.0, 0.0).asin();
    let spread = (theta_red - theta_blue).abs();
    if spread.is_finite() { spread } else { 0.0 }
}

/// Clean-room analytical 2.5D relief heightfield matching `eval_intaglio_relief` in WESL.
#[must_use]
pub fn procedural_relief_height(uv: [f32; 2]) -> f32 {
    let px = (clamp_finite(uv[0], 0.0, 1.0, 0.5) - 0.5) * 2.0;
    let py = (clamp_finite(uv[1], 0.0, 1.0, 0.5) - 0.5) * 2.0;
    let r = (px * px + py * py).sqrt();
    let ang = py.atan2(px);
    let star_outer = 0.32 + 0.30 * (ang * 4.0).cos().abs().powf(3.0);
    let star = (1.0 - smoothstep(star_outer - 0.08, star_outer + 0.04, r)) * (1.0 - 0.32 * r);
    let ring = (1.0 - smoothstep(0.03, 0.08, (r - 0.74).abs())) * 0.58;
    clamp_finite(star.max(ring), 0.0, 1.0, 0.0)
}

/// Finite-difference surface normal matching `eval_intaglio_relief_normal` in WESL.
#[must_use]
pub fn eval_intaglio_relief_normal(uv: [f32; 2], relief_depth: f32) -> [f32; 3] {
    let eps = 0.015_f32;
    let u0 = clamp_finite(uv[0], 0.0, 1.0, 0.5);
    let v0 = clamp_finite(uv[1], 0.0, 1.0, 0.5);
    let dx = procedural_relief_height([u0 + eps, v0]) - procedural_relief_height([u0 - eps, v0]);
    let dy = procedural_relief_height([u0, v0 + eps]) - procedural_relief_height([u0, v0 - eps]);
    let scale = (finite_nonneg(relief_depth) * 6.0).max(0.25);
    safe_normalize_or_up([-dx * scale, scale, -dy * scale])
}

/// March a refracted ray across the analytical intaglio relief heightfield,
/// returning `(hit_depth, hit_uv)` matching `trace_intaglio_layer` in WESL.
#[must_use]
pub fn trace_intaglio_parallax_uv(
    entry_uv: [f32; 2],
    refr_dir: [f32; 3],
    reverse_mode: bool,
    essex_dome: bool,
    use_schlick: bool,
) -> (f32, [f32; 2]) {
    let uv0 = [
        clamp_finite(entry_uv[0], 0.0, 1.0, 0.5),
        clamp_finite(entry_uv[1], 0.0, 1.0, 0.5),
    ];
    let slab_depth = if reverse_mode {
        if essex_dome { 0.52 } else { 0.38 }
    } else {
        0.0
    };
    let relief_depth = if reverse_mode { 0.20 } else { 0.14 };
    let r_dir = safe_normalize_or_up(refr_dir);
    let dome_scale = if essex_dome { 0.55 } else { 0.0 };
    let lens_dir = safe_normalize_or_up([
        r_dir[0] + (uv0[0] - 0.5) * dome_scale * 0.35,
        r_dir[1],
        r_dir[2] + (uv0[1] - 0.5) * dome_scale * 0.35,
    ]);
    let denom_y = lens_dir[1].abs().max(0.18);
    let base_uv = [
        clamp_finite(uv0[0] + (lens_dir[0] / denom_y) * slab_depth, 0.0, 1.0, 0.5),
        clamp_finite(uv0[1] + (lens_dir[2] / denom_y) * slab_depth, 0.0, 1.0, 0.5),
    ];

    let step_count = if use_schlick { 6u32 } else { 10u32 };
    let step_len = relief_depth / step_count as f32;
    for s in 1..=step_count {
        let t_m = s as f32 * step_len;
        let sample_uv = [
            clamp_finite(base_uv[0] + (lens_dir[0] / denom_y) * t_m, 0.0, 1.0, 0.5),
            clamp_finite(base_uv[1] + (lens_dir[2] / denom_y) * t_m, 0.0, 1.0, 0.5),
        ];
        let d_val = procedural_relief_height(sample_uv);
        let frac = t_m / relief_depth.max(0.001);
        let hit_front = !reverse_mode && d_val > 0.04 && frac >= d_val;
        let hit_back = reverse_mode && d_val > 0.04 && frac >= (1.0 - d_val);
        if hit_front || hit_back {
            return (d_val, sample_uv);
        }
    }
    (0.0, base_uv)
}

/// CPU spectral parity trace combining stratified Cauchy dispersion with
/// intaglio / reverse-intaglio / Essex dome relief marching.
///
/// Returns `(linear_rgb, mean_parallax_uv_offset)`.
#[must_use]
pub fn trace_spectral_intaglio_rgb(
    params: &CpuTraceParams<'_>,
    entry_uv: [f32; 2],
    reverse_mode: bool,
    essex_dome: bool,
) -> ([f32; 3], [f32; 2]) {
    let wavelengths = stratified_wavelengths(params.band_count);
    let i_dir = safe_normalize_or_up(params.view_dir);
    let n_ext = safe_normalize_or_up(params.entry_normal);
    let n_env = clamp_finite(params.ambient_ior, 1.0, 4.0, 1.0);
    let relief_depth = if reverse_mode { 0.20 } else { 0.14 };

    let mut xyz = [0.0_f32; 3];
    let mut white_y = 0.0_f32;
    let mut px_sum = 0.0_f32;
    let mut py_sum = 0.0_f32;
    let mut hit_bands = 0.0_f32;

    for lambda_nm in wavelengths {
        let base_l = trace_monochromatic_gem(params, lambda_nm);
        let n_gem = cauchy_ior(lambda_nm, params.b0, params.b1);
        let refr_in = refract3(i_dir, n_ext, n_env / n_gem).unwrap_or(i_dir);
        let (hit_depth, hit_uv) = trace_intaglio_parallax_uv(
            entry_uv,
            refr_in,
            reverse_mode,
            essex_dome,
            params.use_schlick,
        );
        px_sum += hit_uv[0] - entry_uv[0];
        py_sum += hit_uv[1] - entry_uv[1];
        hit_bands += 1.0;

        let intaglio_l = if hit_depth > 0.02 {
            let rn = eval_intaglio_relief_normal(hit_uv, relief_depth);
            let ndotl = dot3(rn, safe_normalize_or_up(params.sun_dir)).max(0.0);
            let boost = if essex_dome { 1.28 } else { 1.0 };
            ((0.30 + 0.70 * hit_depth) * (0.35 + 0.65 * ndotl) * 0.65) * boost
        } else {
            let dx = (entry_uv[0] - 0.5) * 2.0;
            let dy = (entry_uv[1] - 0.5) * 2.0;
            let rim = smoothstep(0.68, 0.96, (dx * dx + dy * dy).sqrt());
            rim * if essex_dome { 0.36 } else { 0.18 }
        };

        let cmf = cie_xyz_weight(lambda_nm);
        let total_l = base_l + intaglio_l;
        xyz[0] += cmf[0] * total_l;
        xyz[1] += cmf[1] * total_l;
        xyz[2] += cmf[2] * total_l;
        white_y += cmf[1];
    }

    let inv_y = 1.0 / white_y.max(1.0e-4);
    let rgb = xyz_to_linear_srgb([xyz[0] * inv_y, xyz[1] * inv_y, xyz[2] * inv_y]);
    let final_rgb = if let Some(limit) = params.ldr_clamp {
        clamp_ldr_hue_preserving(rgb, limit)
    } else {
        rgb
    };
    let inv_b = 1.0 / hit_bands.max(1.0);
    (final_rgb, [px_sum * inv_b, py_sum * inv_b])
}
