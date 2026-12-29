// Multi-layer view-raymarched interior starry-void parallax shader
// authored in native Bevy 0.20.1 WESL module syntax.
// Pure ASCII, zero proprietary IP, portable WGSL/SPIR-V/MSL output.

import package::common_math::{safe_normalize_or_up};

struct AbyssalVoidUniforms {
    view_proj: mat4x4<f32>,
    camera_pos_time: vec4<f32>,
    deep_indigo_layers: vec4<f32>,
    violet_nebula_depth: vec4<f32>,
    cyan_star_density: vec4<f32>,
    rift_dissolve_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: AbyssalVoidUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
};

@if(SOLARI_LIVE)
fn abyssal_solari_boost() -> f32 {
    return constants::SOLARI_BOUNCE_GAIN;
}

@else
fn abyssal_solari_boost() -> f32 {
    return 1.0;
}

@if(REDUCED_MOTION)
fn effective_motion_time(raw_time: f32, drift_speed: f32) -> f32 {
    return raw_time * drift_speed * constants::REDUCED_MOTION_SPEED_SCALE;
}

@else
fn effective_motion_time(raw_time: f32, drift_speed: f32) -> f32 {
    return raw_time * drift_speed;
}

fn hash21(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let x = hash21(p);
    let y = hash21(p + vec2<f32>(19.19, 73.73));
    return vec2<f32>(x, y);
}

fn value_noise(uv: vec2<f32>) -> f32 {
    let i = floor(uv);
    let f = fract(uv);
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm_turbulence(uv: vec2<f32>, drift: f32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var p = uv + vec2<f32>(drift * 0.17, -drift * 0.11);
    for (var i: i32 = 0; i < 4; i = i + 1) {
        sum = sum + amp * value_noise(p);
        p = p * 2.03 + vec2<f32>(1.7, 9.2);
        amp = amp * 0.5;
    }
    return sum;
}

fn voronoi_starfield(uv: vec2<f32>, density: f32, drift: f32) -> f32 {
    let scaled = uv * max(density, 1.0);
    let cell = floor(scaled);
    let local = fract(scaled);
    var min_dist = 1.0;
    var star_seed = 0.0;

    for (var y: i32 = -1; y <= 1; y = y + 1) {
        for (var x: i32 = -1; x <= 1; x = x + 1) {
            let offset = vec2<f32>(f32(x), f32(y));
            let rnd = hash22(cell + offset);
            let jitter = 0.15 + 0.7 * rnd;
            let diff = offset + jitter - local;
            let dist = length(diff);
            if (dist < min_dist) {
                min_dist = dist;
                star_seed = rnd.x;
            }
        }
    }

    let twinkle = 0.72 + 0.28 * sin(drift * 2.5 + star_seed * constants::MATH_TAU);
    let core = smoothstep(0.14, 0.01, min_dist);
    let halo = smoothstep(0.32, 0.04, min_dist) * 0.25;
    let mask = step(0.45, star_seed);
    return (core + halo) * twinkle * mask;
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = uniforms.view_proj * vec4<f32>(in.position, 1.0);
    out.world_pos = in.position;
    out.world_normal = safe_normalize_or_up(in.normal);
    out.world_tangent = safe_normalize_or_up(in.tangent);
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = safe_normalize_or_up(in.world_normal);
    let t = safe_normalize_or_up(in.world_tangent);
    let b = safe_normalize_or_up(cross(n, t));
    let v_dir = safe_normalize_or_up(uniforms.camera_pos_time.xyz - in.world_pos);

    let v_ts = vec3<f32>(dot(v_dir, t), dot(v_dir, b), max(abs(dot(v_dir, n)), 0.12));
    let cos_theta_v = clamp(abs(dot(n, v_dir)), 0.02, 1.0);

    let raw_time = uniforms.camera_pos_time.w;
    let drift_speed = uniforms.rift_dissolve_params.w;
    let motion_t = effective_motion_time(raw_time, drift_speed);

    let layers = i32(clamp(round(uniforms.deep_indigo_layers.w), 1.0, 8.0));
    let parallax_depth = max(uniforms.violet_nebula_depth.w, 0.0);
    let star_density = max(uniforms.cyan_star_density.w, 2.0);

    var void_emission = uniforms.deep_indigo_layers.rgb * 0.45;
    var star_accum = 0.0;
    var nebula_accum = 0.0;

    for (var i: i32 = 0; i < 8; i = i + 1) {
        if (i >= layers) {
            break;
        }
        let depth_t = (f32(i) + 1.0) / f32(layers);
        let parallax_off = -(v_ts.xy / v_ts.z) * depth_t * parallax_depth;
        let layer_uv = in.uv + parallax_off + vec2<f32>(f32(i) * 0.37, f32(i) * 0.61);

        let weight = 1.0 / (1.0 + depth_t * 1.4);
        let layer_nebula = fbm_turbulence(layer_uv * (1.5 + depth_t * 0.8), motion_t * (0.4 + 0.25 * depth_t));
        let layer_stars = voronoi_starfield(layer_uv, star_density * (0.85 + 0.45 * depth_t), motion_t + f32(i) * 1.3);

        nebula_accum = nebula_accum + layer_nebula * weight;
        star_accum = star_accum + layer_stars * weight;
    }

    let inv_layers = 1.0 / max(f32(layers) * 0.65, 1.0);
    let nebula_rgb = uniforms.violet_nebula_depth.rgb * (nebula_accum * inv_layers);
    let star_rgb = uniforms.cyan_star_density.rgb * (star_accum * 1.45);
    void_emission = void_emission + nebula_rgb + star_rgb;

    // Noise-driven cosmic edge dissolve and neon Fresnel rift border.
    let threshold = clamp(uniforms.rift_dissolve_params.x, 0.0, 1.0);
    let border_w = max(uniforms.rift_dissolve_params.y, 0.005);
    let fresnel_pow = max(uniforms.rift_dissolve_params.z, 0.5);
    let edge_noise = fbm_turbulence(in.uv * 4.0, motion_t * 0.6);

    let alpha = smoothstep(threshold - 0.02, threshold + 0.02, edge_noise);
    let border_band = (1.0 - smoothstep(threshold, threshold + border_w, edge_noise)) * alpha;
    let fresnel_rim = pow(clamp(1.0 - cos_theta_v, 0.0, 1.0), fresnel_pow);
    let rift_glow = (border_band * 2.2 + fresnel_rim * 0.95) * abyssal_solari_boost();
    let rift_color = mix(uniforms.violet_nebula_depth.rgb, uniforms.cyan_star_density.rgb, 0.65);

    // Unlit HDR emission exempt from cel-shadow crushing.
    let hdr_out = void_emission * abyssal_solari_boost() + rift_color * rift_glow;
    return vec4<f32>(hdr_out, alpha);
}
