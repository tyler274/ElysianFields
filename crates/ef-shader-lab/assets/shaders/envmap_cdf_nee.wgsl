// Portable hierarchical 2D CDF importance-sampling NEE compute shader for
// environment maps and procedural atmosphere skyboxes.
// Performs bounded binary-search inversion of marginal and conditional CDF
// tables with solid-angle Jacobian and pole guards so output PDFs and radiance
// samples remain finite and non-negative across all target backends.

struct EnvMapNeeUniforms {
    width: u32,
    height: u32,
    env_width: u32,
    env_height: u32,
    frame_index: u32,
    arena_id: u32,
    // bit 0: equirect Y-up flip, bit 1: procedural atmosphere blend, bit 2: MIS power heuristic
    flags: u32,
    pad0: u32,
    env_intensity: f32,
    atmosphere_blend: f32,
    min_solid_angle_pdf: f32,
    max_radiance: f32,
    sun_dir_x: f32,
    sun_dir_y: f32,
    sun_dir_z: f32,
    sun_angular_radius: f32,
};

struct EnvMapNeeSample {
    dir_x: f32,
    dir_y: f32,
    dir_z: f32,
    solid_angle_pdf: f32,
    radiance_r: f32,
    radiance_g: f32,
    radiance_b: f32,
    mis_weight: f32,
};

const PI: f32 = 3.14159265;
const TWO_PI: f32 = 6.28318531;
const INV_FOUR_PI: f32 = 0.07957747;
const MIN_SIN_THETA: f32 = 1.0e-4;
const MIN_SOLID_ANGLE_JACOBIAN: f32 = 1.0e-4;
const MAX_BINARY_SEARCH_ITERS: u32 = 16u;

const FLAG_Y_UP_FLIP: u32 = 1u;
const FLAG_ATMOSPHERE_BLEND: u32 = 2u;
const FLAG_MIS_POWER: u32 = 4u;

@group(0) @binding(0)
var<uniform> uniforms: EnvMapNeeUniforms;

@group(0) @binding(1)
var<storage, read> marginal_cdf: array<f32>;

@group(0) @binding(2)
var<storage, read> conditional_cdf: array<f32>;

@group(0) @binding(3)
var<storage, read> env_radiance: array<vec4<f32>>;

@group(0) @binding(4)
var<storage, read_write> outputs: array<EnvMapNeeSample>;

fn pcg_next(state: ptr<function, u32>) -> u32 {
    let old = *state;
    *state = old * 747796405u + 2891336453u;
    let shifted = ((old >> ((old >> 28u) + 4u)) ^ old) * 277803737u;
    return (shifted >> 22u) ^ shifted;
}

fn rand_f32(state: ptr<function, u32>) -> f32 {
    return clamp(f32(pcg_next(state) >> 8u) * (1.0 / 16777216.0), 0.0, 0.9999999);
}

fn binary_search_marginal(u: f32, count: u32) -> u32 {
    var lo: u32 = 0u;
    var hi: u32 = count - 1u;
    for (var iter: u32 = 0u; iter < MAX_BINARY_SEARCH_ITERS; iter = iter + 1u) {
        if (lo >= hi) {
            break;
        }
        let mid = lo + ((hi - lo) >> 1u);
        let c = marginal_cdf[mid];
        if (c < u) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return min(lo, count - 1u);
}

fn binary_search_conditional(u: f32, row_offset: u32, count: u32) -> u32 {
    var lo: u32 = 0u;
    var hi: u32 = count - 1u;
    for (var iter: u32 = 0u; iter < MAX_BINARY_SEARCH_ITERS; iter = iter + 1u) {
        if (lo >= hi) {
            break;
        }
        let mid = lo + ((hi - lo) >> 1u);
        let c = conditional_cdf[row_offset + mid];
        if (c < u) {
            lo = mid + 1u;
        } else {
            hi = mid;
        }
    }
    return min(lo, count - 1u);
}

fn safe_pow_unit(base: f32, exponent: f32) -> f32 {
    let clamped = clamp(base, 0.0, 1.0);
    return select(0.0, pow(clamped, exponent), clamped > 1.0e-5);
}

fn procedural_atmosphere_sky(dir: vec3<f32>, arena_id: u32) -> vec3<f32> {
    let zenith = clamp(dir.y * 0.5 + 0.5, 0.0, 1.0);
    let horizon = 1.0 - abs(dir.y);

    // Distinct chromatic palettes per planetary arena index.
    var sky_zenith = vec3<f32>(0.05, 0.08, 0.22);
    var sky_horizon = vec3<f32>(0.24, 0.30, 0.45);
    if (arena_id == 1u) {
        sky_zenith = vec3<f32>(0.10, 0.16, 0.34);
        sky_horizon = vec3<f32>(0.48, 0.56, 0.68);
    } else if (arena_id == 2u) {
        sky_zenith = vec3<f32>(0.08, 0.18, 0.26);
        sky_horizon = vec3<f32>(0.58, 0.46, 0.30);
    } else if (arena_id == 3u) {
        sky_zenith = vec3<f32>(0.12, 0.06, 0.24);
        sky_horizon = vec3<f32>(0.62, 0.36, 0.52);
    }

    let base_sky = mix(sky_horizon, sky_zenith, safe_pow_unit(zenith, 1.35))
        + sky_horizon * (0.20 * safe_pow_unit(horizon, 4.0));

    let raw_sun = vec3<f32>(uniforms.sun_dir_x, uniforms.sun_dir_y, uniforms.sun_dir_z);
    let sun_len = max(length(raw_sun), 1.0e-4);
    let sun_dir = raw_sun / sun_len;
    let cos_angle = clamp(dot(dir, sun_dir), 0.0, 1.0);
    let ang_rad = max(uniforms.sun_angular_radius, 0.005);
    let disc = smoothstep(cos(ang_rad * 2.0), cos(ang_rad * 0.5), cos_angle);
    let mie = safe_pow_unit(cos_angle, 24.0) * 0.45;
    let sun_rgb = vec3<f32>(1.0, 0.94, 0.84) * (disc * 4.0 + mie);

    return max(base_sky + sun_rgb, vec3<f32>(0.0));
}

fn clamp_radiance(rgb: vec3<f32>, max_lum: f32) -> vec3<f32> {
    let clean = max(rgb, vec3<f32>(0.0));
    let cap = max(max_lum, 1.0e-4);
    let peak = max(max(clean.x, clean.y), clean.z);
    if (peak > cap) {
        return clean * (cap / peak);
    }
    return clean;
}

@compute @workgroup_size(8, 8, 1)
fn cs_envmap_cdf_nee(@builtin(global_invocation_id) gid: vec3<u32>) {
    let x = gid.x;
    let y = gid.y;
    if (x >= uniforms.width || y >= uniforms.height) {
        return;
    }

    let pixel_idx = y * uniforms.width + x;
    if (pixel_idx >= arrayLength(&outputs)) {
        return;
    }

    var out_sample: EnvMapNeeSample;
    out_sample.dir_x = 0.0;
    out_sample.dir_y = 1.0;
    out_sample.dir_z = 0.0;
    out_sample.solid_angle_pdf = 0.0;
    out_sample.radiance_r = 0.0;
    out_sample.radiance_g = 0.0;
    out_sample.radiance_b = 0.0;
    out_sample.mis_weight = 0.0;

    let env_w = uniforms.env_width;
    let env_h = uniforms.env_height;
    let texel_count = env_w * env_h;
    if (env_w == 0u || env_h == 0u
        || arrayLength(&marginal_cdf) < env_h
        || arrayLength(&conditional_cdf) < texel_count
        || arrayLength(&env_radiance) < texel_count) {
        outputs[pixel_idx] = out_sample;
        return;
    }

    var rng = (pixel_idx * 1973u) ^ (uniforms.frame_index * 9277u) ^ (uniforms.arena_id * 26699u) ^ 0x9E3779B9u;
    let u0 = rand_f32(&rng);
    let u1 = rand_f32(&rng);

    // Stage 1: Marginal CDF inversion across elevation rows.
    let row = binary_search_marginal(u0, env_h);
    let marginal_prev = select(0.0, marginal_cdf[row - 1u], row > 0u);
    let marginal_curr = marginal_cdf[row];
    let marginal_pmf = max(marginal_curr - marginal_prev, 0.0);
    let frac_v = select(
        0.5,
        clamp((u0 - marginal_prev) / max(marginal_pmf, 1.0e-7), 0.0, 1.0),
        marginal_pmf > 1.0e-7,
    );

    // Stage 2: Conditional CDF inversion across azimuth columns within the chosen row.
    let row_offset = row * env_w;
    let col = binary_search_conditional(u1, row_offset, env_w);
    let cond_prev = select(0.0, conditional_cdf[row_offset + col - 1u], col > 0u);
    let cond_curr = conditional_cdf[row_offset + col];
    let cond_pmf = max(cond_curr - cond_prev, 0.0);
    let frac_u = select(
        0.5,
        clamp((u1 - cond_prev) / max(cond_pmf, 1.0e-7), 0.0, 1.0),
        cond_pmf > 1.0e-7,
    );

    let u_coord = (f32(col) + frac_u) / f32(env_w);
    let raw_v = (f32(row) + frac_v) / f32(env_h);
    let v_coord = select(raw_v, 1.0 - raw_v, (uniforms.flags & FLAG_Y_UP_FLIP) != 0u);

    let phi = u_coord * TWO_PI;
    let theta = clamp(v_coord * PI, 0.0, PI);
    let raw_sin_theta = sin(theta);
    let cos_theta = cos(theta);
    let safe_sin_theta = max(raw_sin_theta, MIN_SIN_THETA);

    let raw_dir = vec3<f32>(safe_sin_theta * cos(phi), cos_theta, safe_sin_theta * sin(phi));
    let dir = raw_dir / max(length(raw_dir), 1.0e-6);

    // Solid-angle Jacobian guard: p(w) = p(u, v) / (2 * pi^2 * sin(theta)).
    let uv_pdf = marginal_pmf * cond_pmf * f32(texel_count);
    let jacobian = max(TWO_PI * PI * safe_sin_theta, MIN_SOLID_ANGLE_JACOBIAN);
    let solid_angle_pdf = uv_pdf / jacobian;
    let pdf_floor = max(uniforms.min_solid_angle_pdf, 1.0e-6);

    if (raw_sin_theta <= MIN_SIN_THETA || uv_pdf <= 0.0 || solid_angle_pdf < pdf_floor) {
        out_sample.dir_x = dir.x;
        out_sample.dir_y = dir.y;
        out_sample.dir_z = dir.z;
        outputs[pixel_idx] = out_sample;
        return;
    }

    let env_texel = env_radiance[row_offset + col];
    var radiance = max(env_texel.xyz, vec3<f32>(0.0)) * max(uniforms.env_intensity, 0.0);
    if ((uniforms.flags & FLAG_ATMOSPHERE_BLEND) != 0u) {
        let blend = clamp(uniforms.atmosphere_blend, 0.0, 1.0);
        let sky = procedural_atmosphere_sky(dir, uniforms.arena_id);
        radiance = mix(radiance, sky, blend);
    }
    radiance = clamp_radiance(radiance, uniforms.max_radiance);

    var mis_weight = 1.0;
    if ((uniforms.flags & FLAG_MIS_POWER) != 0u) {
        let pdf_sq = solid_angle_pdf * solid_angle_pdf;
        let bsdf_sq = INV_FOUR_PI * INV_FOUR_PI;
        mis_weight = pdf_sq / max(pdf_sq + bsdf_sq, 1.0e-12);
    }

    out_sample.dir_x = dir.x;
    out_sample.dir_y = dir.y;
    out_sample.dir_z = dir.z;
    out_sample.solid_angle_pdf = solid_angle_pdf;
    out_sample.radiance_r = radiance.x;
    out_sample.radiance_g = radiance.y;
    out_sample.radiance_b = radiance.z;
    out_sample.mis_weight = clamp(mis_weight, 0.0, 1.0);
    outputs[pixel_idx] = out_sample;
}
