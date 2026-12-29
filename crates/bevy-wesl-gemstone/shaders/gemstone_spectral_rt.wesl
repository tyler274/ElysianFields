// Analytical convex-polyhedron + optional concave cylindrical mandrel spectral
// gemstone raytracer authored in native Bevy 0.20.1 WESL module syntax.
// Pure ASCII, zero proprietary IP, portable WGSL/SPIR-V/MSL output.

import package::common_math::{safe_normalize_or_up};

struct GemstonePlaneUniforms {
    view_proj: mat4x4<f32>,
    camera_pos_exposure: vec4<f32>,
    counts_and_bounces: vec4<u32>,
    dispersion_and_clamp: vec4<f32>,
    absorption_rgb_scale: vec4<f32>,
    pleochroic_rgb_strength: vec4<f32>,
    c_axis_and_roughness: vec4<f32>,
    sun_dir_and_intensity: vec4<f32>,
    planes: array<vec4<f32>, 128>,
    mandrel_axes: array<vec4<f32>, 8>,
    mandrel_origins: array<vec4<f32>, 8>,
};

@group(0) @binding(0)
var<uniform> uniforms: GemstonePlaneUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) local_pos: vec3<f32>,
    @location(1) local_normal: vec3<f32>,
};

struct PolyHit {
    hit: bool,
    t_enter: f32,
    t_exit: f32,
    n_enter: vec3<f32>,
    n_exit: vec3<f32>,
};

struct CylHit {
    hit: bool,
    t_enter: f32,
    t_exit: f32,
    n_enter: vec3<f32>,
    n_exit: vec3<f32>,
};

struct NextExitHit {
    hit: bool,
    t: f32,
    normal_out: vec3<f32>,
};

@if(WEBGL2_LDR)
fn spectral_band_count() -> u32 {
    return 3u;
}

@else
fn spectral_band_count() -> u32 {
    return 6u;
}

@if(WEBGL2_LDR)
fn default_max_bounces() -> u32 {
    return 6u;
}

@else
fn default_max_bounces() -> u32 {
    return 12u;
}

@if(WEBGL2_LDR)
fn use_schlick_default() -> bool {
    return true;
}

@else
fn use_schlick_default() -> bool {
    return false;
}

@if(INTAGLIO)
fn is_intaglio_enabled() -> bool {
    return true;
}

@else
fn is_intaglio_enabled() -> bool {
    return false;
}

@if(REVERSE_INTAGLIO)
fn is_reverse_intaglio_enabled() -> bool {
    return true;
}

@else
fn is_reverse_intaglio_enabled() -> bool {
    return false;
}

@if(ESSEX_CRYSTAL)
fn is_essex_crystal_enabled() -> bool {
    return true;
}

@else
fn is_essex_crystal_enabled() -> bool {
    return false;
}

// Clean-room analytical 2.5D intaglio relief heightfield in [0.0, 1.0].
// Production pipelines may bind an orthographic depth map at an extended group.
fn eval_intaglio_relief(uv: vec2<f32>) -> f32 {
    let p = (clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) - vec2<f32>(0.5)) * 2.0;
    let r = length(p);
    let ang = atan2(p.y, p.x);
    let star_outer = 0.32 + 0.30 * pow(abs(cos(ang * 4.0)), 3.0);
    let star = (1.0 - smoothstep(star_outer - 0.08, star_outer + 0.04, r)) * (1.0 - 0.32 * r);
    let ring = (1.0 - smoothstep(0.03, 0.08, abs(r - 0.74))) * 0.58;
    return clamp(max(star, ring), 0.0, 1.0);
}

fn eval_intaglio_relief_normal(uv: vec2<f32>, relief_depth: f32) -> vec3<f32> {
    let eps = 0.015;
    let dx = eval_intaglio_relief(uv + vec2<f32>(eps, 0.0)) - eval_intaglio_relief(uv - vec2<f32>(eps, 0.0));
    let dy = eval_intaglio_relief(uv + vec2<f32>(0.0, eps)) - eval_intaglio_relief(uv - vec2<f32>(0.0, eps));
    let scale = max(relief_depth * 6.0, 0.25);
    return safe_normalize_or_up(vec3<f32>(-dx * scale, scale, -dy * scale));
}

fn cauchy_ior(lambda_nm: f32, b0: f32, b1: f32) -> f32 {
    let lambda_um = max(lambda_nm * 0.001, 0.2);
    return max(b0 + b1 / (lambda_um * lambda_um), 1.0);
}

fn fresnel_schlick_dielectric(cos_i: f32, eta: f32) -> f32 {
    let c_i = clamp(abs(cos_i), 0.0, 1.0);
    let sin2_t = eta * eta * max(1.0 - c_i * c_i, 0.0);
    if (sin2_t >= 1.0) {
        return 1.0;
    }
    let cos_x = select(c_i, sqrt(max(1.0 - sin2_t, 0.0)), eta > 1.0);
    let r_num = (eta - 1.0) / max(eta + 1.0, constants::EPSILON_DENOM);
    let f0 = r_num * r_num;
    let m = clamp(1.0 - cos_x, 0.0, 1.0);
    let m2 = m * m;
    return clamp(f0 + (1.0 - f0) * m2 * m2 * m, 0.0, 1.0);
}

fn fresnel_exact_dielectric(cos_i: f32, n1: f32, n2: f32) -> f32 {
    let c_i = clamp(abs(cos_i), 0.0, 1.0);
    let safe_n1 = max(n1, 1.0);
    let safe_n2 = max(n2, 1.0);
    let eta = safe_n1 / safe_n2;
    let sin2_t = eta * eta * max(1.0 - c_i * c_i, 0.0);
    if (sin2_t >= 1.0) {
        return 1.0;
    }
    let c_t = sqrt(max(1.0 - sin2_t, 0.0));
    let rs_denom = max(safe_n1 * c_i + safe_n2 * c_t, constants::EPSILON_DENOM);
    let rp_denom = max(safe_n1 * c_t + safe_n2 * c_i, constants::EPSILON_DENOM);
    let rs = (safe_n1 * c_i - safe_n2 * c_t) / rs_denom;
    let rp = (safe_n1 * c_t - safe_n2 * c_i) / rp_denom;
    return clamp(0.5 * (rs * rs + rp * rp), 0.0, 1.0);
}

fn eval_fresnel(cos_i: f32, n1: f32, n2: f32, fast_schlick: bool) -> f32 {
    if (fast_schlick) {
        return fresnel_schlick_dielectric(cos_i, max(n1, 1.0) / max(n2, 1.0));
    }
    return fresnel_exact_dielectric(cos_i, n1, n2);
}

// Piecewise-Gaussian analytic fit to CIE 1931 2-degree color matching functions.
fn cie_xyz_weight(lambda_nm: f32) -> vec3<f32> {
    let tx1 = (lambda_nm - 442.0) * select(0.0374, 0.0624, lambda_nm < 442.0);
    let tx2 = (lambda_nm - 599.8) * select(0.0323, 0.0264, lambda_nm < 599.8);
    let tx3 = (lambda_nm - 501.1) * select(0.0382, 0.0490, lambda_nm < 501.1);
    let x = 0.362 * exp(-0.5 * tx1 * tx1) + 1.056 * exp(-0.5 * tx2 * tx2) - 0.065 * exp(-0.5 * tx3 * tx3);

    let ty1 = (lambda_nm - 568.8) * select(0.0247, 0.0213, lambda_nm < 568.8);
    let ty2 = (lambda_nm - 530.9) * select(0.0322, 0.0613, lambda_nm < 530.9);
    let y = 0.821 * exp(-0.5 * ty1 * ty1) + 0.286 * exp(-0.5 * ty2 * ty2);

    let tz1 = (lambda_nm - 437.0) * select(0.0278, 0.0845, lambda_nm < 437.0);
    let tz2 = (lambda_nm - 459.0) * select(0.0725, 0.0385, lambda_nm < 459.0);
    let z = 1.217 * exp(-0.5 * tz1 * tz1) + 0.681 * exp(-0.5 * tz2 * tz2);

    return max(vec3<f32>(x, y, z), vec3<f32>(0.0));
}

fn xyz_to_linear_srgb(xyz: vec3<f32>) -> vec3<f32> {
    let r = 3.2406 * xyz.x - 1.5372 * xyz.y - 0.4986 * xyz.z;
    let g = -0.9689 * xyz.x + 1.8758 * xyz.y + 0.0415 * xyz.z;
    let b = 0.0557 * xyz.x - 0.2040 * xyz.y + 1.0570 * xyz.z;
    return max(vec3<f32>(r, g, b), vec3<f32>(0.0));
}

fn spectral_absorption_coeff(lambda_nm: f32, rgb_coeff: vec3<f32>) -> f32 {
    let t = clamp((lambda_nm - 430.0) / 250.0, 0.0, 1.0);
    let w_b = max(1.0 - t * 2.0, 0.0);
    let w_g = max(1.0 - abs(t - 0.5) * 2.0, 0.0);
    let w_r = max((t - 0.5) * 2.0, 0.0);
    let w_sum = max(w_r + w_g + w_b, constants::EPSILON_DENOM);
    let coeff = (rgb_coeff.r * w_r + rgb_coeff.g * w_g + rgb_coeff.b * w_b) / w_sum;
    return max(coeff, 0.0);
}

@if(PLEOCHROIC)
fn effective_absorption_rgb(dir: vec3<f32>) -> vec3<f32> {
    let c_axis = safe_normalize_or_up(uniforms.c_axis_and_roughness.xyz);
    let strength = clamp(uniforms.pleochroic_rgb_strength.w, 0.0, 1.0);
    let cos_c = abs(dot(safe_normalize_or_up(dir), c_axis));
    let blend = strength * cos_c * cos_c;
    return mix(uniforms.absorption_rgb_scale.rgb, uniforms.pleochroic_rgb_strength.rgb, blend);
}

@else
fn effective_absorption_rgb(dir: vec3<f32>) -> vec3<f32> {
    let _unused_dir = dir;
    return uniforms.absorption_rgb_scale.rgb;
}

fn intersect_convex_polyhedron(ro: vec3<f32>, rd: vec3<f32>, plane_count: u32) -> PolyHit {
    var result: PolyHit;
    result.hit = false;
    result.t_enter = -1.0e20;
    result.t_exit = 1.0e20;
    result.n_enter = vec3<f32>(0.0, 1.0, 0.0);
    result.n_exit = vec3<f32>(0.0, -1.0, 0.0);

    let count = min(plane_count, 128u);
    if (count == 0u) {
        return result;
    }

    for (var i: u32 = 0u; i < 128u; i = i + 1u) {
        if (i >= count) {
            break;
        }
        let plane = uniforms.planes[i];
        let n = safe_normalize_or_up(plane.xyz);
        let d = plane.w;
        let denom = dot(n, rd);
        let dist = d - dot(n, ro);

        if (abs(denom) < 1.0e-6) {
            if (dist < 0.0) {
                return result;
            }
        } else {
            let t_plane = dist / denom;
            if (denom < 0.0) {
                if (t_plane > result.t_enter) {
                    result.t_enter = t_plane;
                    result.n_enter = n;
                }
            } else if (t_plane < result.t_exit) {
                result.t_exit = t_plane;
                result.n_exit = n;
            }
            if (result.t_enter > result.t_exit) {
                return result;
            }
        }
    }

    if (result.t_exit > constants::GEM_RAY_EPS) {
        result.hit = true;
    }
    return result;
}

@if(CONCAVE_MANDREL)
fn intersect_capped_cylinder(
    ro: vec3<f32>,
    rd: vec3<f32>,
    axis_and_r: vec4<f32>,
    origin_and_hlen: vec4<f32>,
) -> CylHit {
    var result: CylHit;
    result.hit = false;
    result.t_enter = 1.0e20;
    result.t_exit = -1.0e20;
    result.n_enter = vec3<f32>(0.0, 1.0, 0.0);
    result.n_exit = vec3<f32>(0.0, -1.0, 0.0);

    let axis = safe_normalize_or_up(axis_and_r.xyz);
    let radius = max(axis_and_r.w, 1.0e-4);
    let center = origin_and_hlen.xyz;
    let half_len = max(origin_and_hlen.w, 1.0e-4);

    let oc = ro - center;
    let rd_dot_a = dot(rd, axis);
    let oc_dot_a = dot(oc, axis);
    let rd_perp = rd - axis * rd_dot_a;
    let oc_perp = oc - axis * oc_dot_a;

    let qa = dot(rd_perp, rd_perp);
    let qb = 2.0 * dot(oc_perp, rd_perp);
    let qc = dot(oc_perp, oc_perp) - radius * radius;

    if (qa < 1.0e-6) {
        return result;
    }
    let disc = qb * qb - 4.0 * qa * qc;
    if (disc < 0.0) {
        return result;
    }

    let sqrt_d = sqrt(disc);
    let inv_2a = 0.5 / qa;
    let t0 = (-qb - sqrt_d) * inv_2a;
    let t1 = (-qb + sqrt_d) * inv_2a;

    let h0 = dot((ro + rd * t0) - center, axis);
    let h1 = dot((ro + rd * t1) - center, axis);
    let valid0 = abs(h0) <= half_len;
    let valid1 = abs(h1) <= half_len;

    if (!valid0 && !valid1) {
        return result;
    }

    let p0 = ro + rd * t0 - center;
    let radial0 = p0 - axis * h0;
    let p1 = ro + rd * t1 - center;
    let radial1 = p1 - axis * h1;

    result.hit = true;
    result.t_enter = t0;
    result.t_exit = t1;
    // Concave interior normal points toward the removed cylinder axis.
    result.n_enter = -safe_normalize_or_up(radial0);
    result.n_exit = -safe_normalize_or_up(radial1);
    return result;
}

@if(CONCAVE_MANDREL)
fn find_next_exit(
    ro: vec3<f32>,
    rd: vec3<f32>,
    plane_count: u32,
    mandrel_count: u32,
) -> NextExitHit {
    var out: NextExitHit;
    out.hit = false;
    out.t = 1.0e20;
    out.normal_out = vec3<f32>(0.0, 1.0, 0.0);

    let poly = intersect_convex_polyhedron(ro, rd, plane_count);
    if (!poly.hit) {
        return out;
    }
    out.hit = true;
    out.t = poly.t_exit;
    out.normal_out = poly.n_exit;

    let m_count = min(mandrel_count, 8u);
    for (var m: u32 = 0u; m < 8u; m = m + 1u) {
        if (m >= m_count) {
            break;
        }
        let cyl = intersect_capped_cylinder(
            ro,
            rd,
            uniforms.mandrel_axes[m],
            uniforms.mandrel_origins[m],
        );
        if (cyl.hit && cyl.t_enter > constants::GEM_RAY_EPS && cyl.t_enter < out.t) {
            out.t = cyl.t_enter;
            // Outward normal from crystal body is opposite the inward cylinder axis normal.
            out.normal_out = -cyl.n_enter;
        }
    }
    return out;
}

@else
fn find_next_exit(
    ro: vec3<f32>,
    rd: vec3<f32>,
    plane_count: u32,
    mandrel_count: u32,
) -> NextExitHit {
    let _unused_mc = mandrel_count;
    var out: NextExitHit;
    out.hit = false;
    out.t = 1.0e20;
    out.normal_out = vec3<f32>(0.0, 1.0, 0.0);

    let poly = intersect_convex_polyhedron(ro, rd, plane_count);
    if (poly.hit) {
        out.hit = true;
        out.t = poly.t_exit;
        out.normal_out = poly.n_exit;
    }
    return out;
}

// Offline studio/IBL environment lookup producing crisp facet sparkle and fire contrast.
fn sample_gem_environment(dir: vec3<f32>, roughness: f32) -> f32 {
    let d = safe_normalize_or_up(dir);
    let sun_dir = safe_normalize_or_up(uniforms.sun_dir_and_intensity.xyz);
    let sun_intensity = max(uniforms.sun_dir_and_intensity.w, 0.0);
    let sharp = mix(96.0, 12.0, clamp(roughness, 0.0, 1.0));

    let overhead = pow(max(dot(d, sun_dir), 0.0), sharp) * sun_intensity;
    let softbox_a = smoothstep(0.55, 0.92, dot(d, safe_normalize_or_up(vec3<f32>(0.72, 0.62, 0.30)))) * 2.1;
    let softbox_b = smoothstep(0.58, 0.94, dot(d, safe_normalize_or_up(vec3<f32>(-0.70, 0.52, -0.49)))) * 1.6;
    let horizon_band = smoothstep(0.0, 0.25, 1.0 - abs(d.y)) * (0.28 + 0.18 * sin(atan2(d.z, d.x) * 6.0));
    let hemisphere = mix(0.06, 0.52, clamp(d.y * 0.5 + 0.5, 0.0, 1.0));
    let contrast_ring = select(0.18, 1.15, abs(d.y) > 0.32 && abs(d.y) < 0.72);
    return max(hemisphere + overhead + softbox_a + softbox_b + horizon_band * contrast_ring, 0.02);
}

@if(INTAGLIO)
fn trace_intaglio_layer(
    entry_pos: vec3<f32>,
    refr_in: vec3<f32>,
    n_gem: f32,
    n_env: f32,
    roughness: f32,
) -> f32 {
    let reverse_mode = is_reverse_intaglio_enabled();
    let essex_mode = is_essex_crystal_enabled();
    let uv0 = clamp(entry_pos.xz * 0.5 + vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(1.0));
    let slab_depth = select(0.0, select(0.38, 0.52, essex_mode), reverse_mode);
    let relief_depth = select(0.14, 0.20, reverse_mode);
    let r_dir = safe_normalize_or_up(refr_in);
    let dome_vec = (uv0 - vec2<f32>(0.5)) * select(0.0, 0.55, essex_mode);
    let lens_dir = safe_normalize_or_up(vec3<f32>(r_dir.x + dome_vec.x * 0.35, r_dir.y, r_dir.z + dome_vec.y * 0.35));
    let denom_y = max(abs(lens_dir.y), 0.18);
    let base_uv = clamp(uv0 + (lens_dir.xz / denom_y) * slab_depth, vec2<f32>(0.0), vec2<f32>(1.0));

    var hit_depth: f32 = 0.0;
    var hit_uv: vec2<f32> = base_uv;
    let step_count: u32 = select(10u, 6u, use_schlick_default());
    let step_len = relief_depth / f32(step_count);
    for (var s: u32 = 1u; s <= 10u; s = s + 1u) {
        if (s > step_count) {
            break;
        }
        let t_m = f32(s) * step_len;
        let sample_uv = clamp(base_uv + (lens_dir.xz / denom_y) * t_m, vec2<f32>(0.0), vec2<f32>(1.0));
        let d_val = eval_intaglio_relief(sample_uv);
        let frac = t_m / max(relief_depth, 0.001);
        let hit_front = (!reverse_mode) && d_val > 0.04 && frac >= d_val;
        let hit_back = reverse_mode && d_val > 0.04 && frac >= (1.0 - d_val);
        if (hit_front || hit_back) {
            hit_depth = d_val;
            hit_uv = sample_uv;
            break;
        }
    }

    if (hit_depth <= 0.02) {
        let rim = smoothstep(0.68, 0.96, length((uv0 - vec2<f32>(0.5)) * 2.0));
        return rim * select(0.18, 0.36, essex_mode);
    }

    let r_normal = eval_intaglio_relief_normal(hit_uv, relief_depth);
    let sun_dir = safe_normalize_or_up(uniforms.sun_dir_and_intensity.xyz);
    let ndotl = max(dot(r_normal, sun_dir), 0.0);
    let f_r = eval_fresnel(abs(dot(r_normal, -lens_dir)), n_gem, n_env, use_schlick_default());
    let env_l = sample_gem_environment(reflect(lens_dir, r_normal), roughness);
    let frosted_ghost = (0.30 + 0.70 * hit_depth) * (0.35 + 0.65 * ndotl);
    let essex_boost = select(1.0, 1.28, essex_mode);
    return (frosted_ghost * 0.65 + env_l * f_r * 0.45) * essex_boost;
}

@else
fn trace_intaglio_layer(
    entry_pos: vec3<f32>,
    refr_in: vec3<f32>,
    n_gem: f32,
    n_env: f32,
    roughness: f32,
) -> f32 {
    let _u_pos = entry_pos;
    let _u_dir = refr_in;
    let _u_ng = n_gem;
    let _u_ne = n_env;
    let _u_r = roughness;
    return 0.0;
}

fn trace_monochromatic_gem(
    entry_pos: vec3<f32>,
    view_dir: vec3<f32>,
    entry_normal: vec3<f32>,
    lambda_nm: f32,
    plane_count: u32,
    mandrel_count: u32,
    max_bounces: u32,
    fast_schlick: bool,
) -> f32 {
    let b0 = uniforms.dispersion_and_clamp.x;
    let b1 = uniforms.dispersion_and_clamp.y;
    let n_env = max(uniforms.dispersion_and_clamp.w, 1.0);
    let n_gem = cauchy_ior(lambda_nm, b0, b1);
    let roughness = clamp(uniforms.c_axis_and_roughness.w, 0.0, 1.0);
    let path_scale = max(uniforms.absorption_rgb_scale.w, 0.0);

    let i_dir = safe_normalize_or_up(view_dir);
    let n_ext = safe_normalize_or_up(entry_normal);
    let cos_entry = clamp(dot(-i_dir, n_ext), 0.0, 1.0);
    let f_ext = eval_fresnel(cos_entry, n_env, n_gem, fast_schlick);
    let ext_refl = sample_gem_environment(reflect(i_dir, n_ext), roughness) * f_ext;

    let eta_in = n_env / n_gem;
    let refr_in = refract(i_dir, n_ext, eta_in);
    if (dot(refr_in, refr_in) < 1.0e-6) {
        return ext_refl;
    }

    var ro = entry_pos - n_ext * constants::GEM_RAY_EPS;
    var rd = safe_normalize_or_up(refr_in);
    var throughput = max(1.0 - f_ext, 0.0);
    var radiance = ext_refl;
    if (is_intaglio_enabled()) {
        let relief_l = trace_intaglio_layer(entry_pos, rd, n_gem, n_env, roughness);
        radiance = radiance + throughput * relief_l;
    }
    let eta_out = n_gem / n_env;

    for (var bounce: u32 = 0u; bounce < 12u; bounce = bounce + 1u) {
        if (bounce >= max_bounces || throughput < 0.001) {
            break;
        }
        let hit = find_next_exit(ro, rd, plane_count, mandrel_count);
        if (!hit.hit) {
            radiance = radiance + throughput * sample_gem_environment(rd, roughness);
            break;
        }

        let seg_len = max(hit.t, 0.0);
        let abs_rgb = effective_absorption_rgb(rd);
        let alpha_lambda = spectral_absorption_coeff(lambda_nm, abs_rgb);
        let transmittance = clamp(exp(-alpha_lambda * seg_len * path_scale), 0.0, 1.0);
        throughput = throughput * transmittance;

        let hit_pos = ro + rd * seg_len;
        let n_in = -safe_normalize_or_up(hit.normal_out);
        let cos_int = clamp(dot(-rd, n_in), 0.0, 1.0);
        let f_int = eval_fresnel(cos_int, n_gem, n_env, fast_schlick);

        let sin2_t = eta_out * eta_out * max(1.0 - cos_int * cos_int, 0.0);
        if (sin2_t < 1.0) {
            let refr_out = refract(rd, n_in, eta_out);
            if (dot(refr_out, refr_out) > 1.0e-6) {
                let exit_l = sample_gem_environment(refr_out, roughness);
                radiance = radiance + throughput * (1.0 - f_int) * exit_l;
            }
        }

        rd = safe_normalize_or_up(reflect(rd, n_in));
        ro = hit_pos + n_in * constants::GEM_RAY_EPS;
        throughput = throughput * f_int;
    }

    return max(radiance, 0.0);
}

@if(WEBGL2_LDR)
fn apply_output_tone_clamp(rgb: vec3<f32>, ldr_clamp: f32) -> vec3<f32> {
    let c = max(rgb, vec3<f32>(0.0));
    let limit = clamp(ldr_clamp, 0.05, 1.0);
    let peak = max(c.r, max(c.g, c.b));
    if (peak <= limit) {
        return c;
    }
    return c * (limit / max(peak, 1.0e-6));
}

@else
fn apply_output_tone_clamp(rgb: vec3<f32>, ldr_clamp: f32) -> vec3<f32> {
    let _unused_clamp = ldr_clamp;
    return max(rgb, vec3<f32>(0.0));
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = uniforms.view_proj * vec4<f32>(in.position, 1.0);
    out.local_pos = in.position;
    out.local_normal = safe_normalize_or_up(in.normal);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let view_dir = safe_normalize_or_up(in.local_pos - uniforms.camera_pos_exposure.xyz);
    let n_ext = safe_normalize_or_up(in.local_normal);
    let exposure = max(uniforms.camera_pos_exposure.w, 0.0);
    let plane_count = uniforms.counts_and_bounces.x;
    let mandrel_count = uniforms.counts_and_bounces.y;
    let cfg_bounces = uniforms.counts_and_bounces.z;
    let max_bounces = clamp(select(default_max_bounces(), cfg_bounces, cfg_bounces > 0u), 1u, 12u);
    let fast_schlick = select(use_schlick_default(), true, uniforms.counts_and_bounces.w != 0u);

    let band_count = spectral_band_count();
    let lambda_min = 430.0;
    let lambda_max = 680.0;
    let band_width = (lambda_max - lambda_min) / f32(band_count);

    var xyz_accum = vec3<f32>(0.0);
    var white_xyz = vec3<f32>(0.0);

    for (var b: u32 = 0u; b < 6u; b = b + 1u) {
        if (b >= band_count) {
            break;
        }
        let lambda_nm = lambda_min + (f32(b) + 0.5) * band_width;
        let spectral_l = trace_monochromatic_gem(
            in.local_pos,
            view_dir,
            n_ext,
            lambda_nm,
            plane_count,
            mandrel_count,
            max_bounces,
            fast_schlick,
        );
        let cmf = cie_xyz_weight(lambda_nm);
        xyz_accum = xyz_accum + cmf * spectral_l;
        white_xyz = white_xyz + cmf;
    }

    let safe_y = max(white_xyz.y, constants::EPSILON_DENOM);
    let normalized_xyz = xyz_accum / safe_y;
    let linear_rgb = xyz_to_linear_srgb(normalized_xyz) * exposure;
    let final_rgb = apply_output_tone_clamp(linear_rgb, uniforms.dispersion_and_clamp.z);
    return vec4<f32>(final_rgb, 1.0);
}
