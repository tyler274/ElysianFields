// Wind-slanted motion-blurred rain streak ribbons and HDR branching lightning
// bolt core/corona emissive shader authored in native Bevy 0.20.1 WESL syntax.
// Pure ASCII, zero proprietary IP, portable WGSL/SPIR-V/MSL output.

import package::common_math::{
    safe_normalize_or_up,
};

struct WeatherFxUniforms {
    view_proj: mat4x4<f32>,
    camera_pos_time: vec4<f32>,
    wind_dir_rain_density: vec4<f32>,
    tint_and_intensity: vec4<f32>,
    fx_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: WeatherFxUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) seed_and_width: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) seed: f32,
};

fn hash11(x: f32) -> f32 {
    return fract(sin(x * 127.1 + 311.7) * 43758.5453);
}

@if(LIGHTNING_BOLT)
fn displace_weather_vertex(pos: vec3<f32>, uv: vec2<f32>, seed: f32, width: f32) -> vec3<f32> {
    let time_secs = uniforms.camera_pos_time.w;
    let jagged = sin(uv.y * 19.0 + seed * 6.0 + floor(time_secs * 18.0) * 1.7) * 0.14
        + sin(uv.y * 43.0 - seed * 11.0) * 0.06;
    let w_offset = (uv.x - 0.5) * max(width, 0.01) * 1.6;
    return pos + vec3<f32>(jagged + w_offset, 0.0, 0.0);
}

@else
fn displace_weather_vertex(pos: vec3<f32>, uv: vec2<f32>, seed: f32, width: f32) -> vec3<f32> {
    let wind = uniforms.wind_dir_rain_density.xyz;
    let streak_len = max(uniforms.fx_params.x, 0.05);
    let slant = wind * ((uv.y - 0.5) * streak_len);
    let jitter = (hash11(seed) - 0.5) * 0.02;
    let side = (uv.x - 0.5) * max(width, 0.002);
    return pos + slant + vec3<f32>(side + jitter, 0.0, 0.0);
}

@if(LIGHTNING_BOLT)
fn eval_weather_emissive(uv: vec2<f32>, seed: f32) -> vec4<f32> {
    let time_secs = uniforms.camera_pos_time.w;
    let intensity = max(uniforms.tint_and_intensity.w, 0.0);
    let flash_phase = clamp(uniforms.fx_params.z, 0.0, 1.0);
    let softness = max(uniforms.fx_params.y, 0.02);

    // Branching center spine using multi-frequency lateral displacement.
    let tick = floor(time_secs * 20.0);
    let spine = 0.5
        + sin(uv.y * 16.0 + seed * 9.0 + tick * 2.1) * 0.11
        + sin(uv.y * 37.0 - seed * 13.0) * 0.05;
    let dist_main = abs(uv.x - spine);

    // Secondary fork branching off near upper mid-span.
    let branch_t = clamp((uv.y - 0.32) / 0.55, 0.0, 1.0);
    let branch_spine = spine + branch_t * 0.28 + sin(uv.y * 29.0 + seed * 5.0) * 0.03;
    let branch_gate = select(0.0, 1.0, uv.y > 0.32);
    let dist_branch = abs(uv.x - branch_spine);

    let core_main = exp(-(dist_main * dist_main) / max(softness * softness * 0.06, 0.0002));
    let corona_main = exp(-dist_main / max(softness * 0.9, 0.03));
    let core_branch = branch_gate * 0.65 * exp(-(dist_branch * dist_branch) / max(softness * softness * 0.10, 0.0004));
    let corona_branch = branch_gate * 0.45 * exp(-dist_branch / max(softness * 1.1, 0.04));

    let env = smoothstep(0.0, 0.06, uv.y) * (1.0 - smoothstep(0.92, 1.0, uv.y));
    let flash = 0.25 + 0.75 * flash_phase;
    let core = (core_main + core_branch) * env * flash;
    let corona = (corona_main + corona_branch) * env * flash;

    let tint = max(uniforms.tint_and_intensity.rgb, vec3<f32>(0.0));
    let rgb = (vec3<f32>(1.0) * core * 2.4 + tint * corona * 1.35) * intensity;
    let alpha = clamp(core + corona * 0.7, 0.0, 1.0);
    return vec4<f32>(rgb, alpha);
}

@else
fn eval_weather_emissive(uv: vec2<f32>, seed: f32) -> vec4<f32> {
    let time_secs = uniforms.camera_pos_time.w;
    let density = clamp(uniforms.wind_dir_rain_density.w, 0.0, 2.0);
    let intensity = max(uniforms.tint_and_intensity.w, 0.0);
    let softness = max(uniforms.fx_params.y, 0.05);

    let radial = abs(uv.x - 0.5) * 2.0;
    let cross_fade = 1.0 - smoothstep(0.0, clamp(softness * 2.5, 0.15, 1.0), radial);

    let scroll = fract(uv.y - time_secs * (1.8 + 0.6 * hash11(seed)) + hash11(seed * 2.3));
    let head_fade = smoothstep(0.0, 0.22, scroll);
    let tail_fade = 1.0 - smoothstep(0.65, 1.0, scroll);
    let streak_alpha = clamp(cross_fade * head_fade * tail_fade * min(density, 1.0), 0.0, 1.0);

    let tint = max(uniforms.tint_and_intensity.rgb, vec3<f32>(0.0));
    let rgb = tint * streak_alpha * intensity;
    return vec4<f32>(rgb, streak_alpha);
}

@if(WEBGL2_LDR)
fn apply_weather_tone_clamp(rgb: vec3<f32>, shoulder: f32) -> vec3<f32> {
    let c = max(rgb, vec3<f32>(0.0));
    let limit = clamp(shoulder, 0.1, 1.0);
    let peak = max(c.r, max(c.g, c.b));
    if (peak <= limit) {
        return c;
    }
    let compressed = limit * (peak / (peak + 0.5 * limit));
    let final_peak = min(compressed, 1.0);
    return c * (final_peak / max(peak, constants::EPSILON_DENOM));
}

@else
fn apply_weather_tone_clamp(rgb: vec3<f32>, shoulder: f32) -> vec3<f32> {
    let _u_shoulder = shoulder;
    return max(rgb, vec3<f32>(0.0));
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let _n = safe_normalize_or_up(in.normal);
    let world_pos = displace_weather_vertex(in.position, in.uv, in.seed_and_width.x, in.seed_and_width.y);

    var out: VertexOutput;
    out.clip_position = uniforms.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.uv = in.uv;
    out.seed = in.seed_and_width.x;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let raw = eval_weather_emissive(in.uv, in.seed);
    let final_rgb = apply_weather_tone_clamp(raw.rgb, uniforms.fx_params.w);
    return vec4<f32>(final_rgb, raw.a);
}
