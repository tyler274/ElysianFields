// Wet cobblestone darkening, height-based puddle masking, animated concentric
// Voronoi raindrop impact ripples, and grazing Fresnel overcast sky/lamp reflection
// shader authored in native Bevy 0.20.1 WESL module syntax.
// Pure ASCII, zero proprietary IP, portable WGSL/SPIR-V/MSL output.

import package::common_math::{
    safe_normalize_or_up,
    schlick_fresnel_scalar,
    ggx_distribution,
};

struct PuddleUniforms {
    view_proj: mat4x4<f32>,
    camera_pos_time: vec4<f32>,
    light_dir_intensity: vec4<f32>,
    cobble_albedo_wetness: vec4<f32>,
    sky_lamp_tint_fog: vec4<f32>,
    puddle_params: vec4<f32>,
    ripple_and_tone: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: PuddleUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) height_and_wear: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) height_and_wear: vec2<f32>,
};

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let px = dot(p, vec2<f32>(127.1, 311.7));
    let py = dot(p, vec2<f32>(269.5, 183.3));
    return fract(sin(vec2<f32>(px, py)) * 43758.5453);
}

fn ior_to_f0(ior: f32) -> f32 {
    let safe_ior = clamp(ior, 1.0, 2.5);
    let r = (safe_ior - 1.0) / (safe_ior + 1.0);
    return r * r;
}

@if(PUDDLE_RIPPLES)
fn eval_voronoi_ripple_normal(uv: vec2<f32>, time_secs: f32, puddle_mask: f32) -> vec3<f32> {
    let freq = max(uniforms.ripple_and_tone.x, 1.0);
    let speed = max(uniforms.ripple_and_tone.y, 0.0);
    let amp = clamp(uniforms.ripple_and_tone.z, 0.0, 1.0);

    let p = uv * freq;
    let base_cell = floor(p);
    let frac_p = fract(p);

    var acc = vec2<f32>(0.0, 0.0);
    for (var oy = -1; oy <= 1; oy = oy + 1) {
        for (var ox = -1; ox <= 1; ox = ox + 1) {
            let neighbor = vec2<f32>(f32(ox), f32(oy));
            let cell_id = base_cell + neighbor;
            let rnd = hash22(cell_id);
            let center = neighbor + 0.15 + 0.70 * rnd;
            let delta = frac_p - center;
            let dist = sqrt(dot(delta, delta));

            let phase = fract(time_secs * speed * (0.65 + 0.55 * rnd.x) + rnd.y);
            let ring_r = phase * 0.85;
            let band = dist - ring_r;
            let envelope = (1.0 - phase) * exp(-band * band * 95.0);
            let wave = cos(band * 46.0) * envelope;
            let dir = delta / max(dist, 0.02);
            acc = acc + dir * wave;
        }
    }

    let slope = acc * (amp * puddle_mask * 0.45);
    return safe_normalize_or_up(vec3<f32>(-slope.x, 1.0, -slope.y));
}

@else
fn eval_voronoi_ripple_normal(uv: vec2<f32>, time_secs: f32, puddle_mask: f32) -> vec3<f32> {
    let _u_uv = uv;
    let _u_t = time_secs;
    let _u_m = puddle_mask;
    return vec3<f32>(0.0, 1.0, 0.0);
}

@if(WEBGL2_LDR)
fn apply_puddle_tone_clamp(rgb: vec3<f32>, shoulder: f32) -> vec3<f32> {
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
fn apply_puddle_tone_clamp(rgb: vec3<f32>, shoulder: f32) -> vec3<f32> {
    let _u_shoulder = shoulder;
    return max(rgb, vec3<f32>(0.0));
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let n = safe_normalize_or_up(in.normal);
    var out: VertexOutput;
    out.clip_position = uniforms.view_proj * vec4<f32>(in.position, 1.0);
    out.world_pos = in.position;
    out.world_normal = n;
    out.uv = in.uv;
    out.height_and_wear = in.height_and_wear;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let n_base = safe_normalize_or_up(in.world_normal);
    let v_dir = safe_normalize_or_up(uniforms.camera_pos_time.xyz - in.world_pos);
    let l_dir = safe_normalize_or_up(uniforms.light_dir_intensity.xyz);
    let time_secs = uniforms.camera_pos_time.w;
    let light_intensity = max(uniforms.light_dir_intensity.w, 0.0);

    let wetness = clamp(uniforms.cobble_albedo_wetness.w, 0.0, 1.0);
    let porosity = clamp(uniforms.puddle_params.w, 0.0, 1.0);
    let height_threshold = uniforms.puddle_params.x;
    let edge_soft = max(uniforms.puddle_params.y, 0.01);

    // Height-based puddle mask concentrating water in recessed cobblestone troughs.
    let puddle_mask = (1.0 - smoothstep(height_threshold - edge_soft, height_threshold + edge_soft, in.height_and_wear.x))
        * smoothstep(0.08, 0.65, wetness);
    let cobble_wet = clamp(wetness * (0.75 + 0.25 * in.height_and_wear.y), 0.0, 1.0);

    // Lagarde stone darkening and subtle damp saturation retention.
    let base_albedo = max(uniforms.cobble_albedo_wetness.rgb, vec3<f32>(0.0));
    let dark_scale = mix(1.0, 0.34, cobble_wet * porosity);
    let wet_albedo = base_albedo * dark_scale;

    let ripple_n = eval_voronoi_ripple_normal(in.uv, time_secs, puddle_mask);
    let n_eff = safe_normalize_or_up(mix(n_base, ripple_n, puddle_mask));

    let h_dir = safe_normalize_or_up(l_dir + v_dir);
    let n_dot_l = max(dot(n_eff, l_dir), 0.0);
    let n_dot_v = clamp(abs(dot(n_eff, v_dir)), 0.03, 1.0);
    let n_dot_h = max(dot(n_eff, h_dir), 0.0);

    let f0 = ior_to_f0(uniforms.puddle_params.z);
    let fresnel = schlick_fresnel_scalar(n_dot_v, f0);
    let roughness = mix(mix(0.76, 0.28, cobble_wet), 0.035, puddle_mask);
    let alpha = roughness * roughness;
    let spec = ggx_distribution(n_dot_h, alpha) * fresnel * light_intensity;

    let sky_tint = max(uniforms.sky_lamp_tint_fog.rgb, vec3<f32>(0.0));
    let refl_weight = clamp(puddle_mask * 0.85 + cobble_wet * 0.25, 0.0, 1.0);
    let refl_rgb = sky_tint * fresnel * refl_weight * 1.45;
    let diff_rgb = wet_albedo * (0.20 + 0.80 * n_dot_l) * (1.0 - 0.55 * puddle_mask);

    // Overcast distance fog attenuation.
    let dist = length(uniforms.camera_pos_time.xyz - in.world_pos);
    let fog_density = max(uniforms.sky_lamp_tint_fog.w, 0.0);
    let fog_factor = 1.0 - exp(-dist * fog_density);
    let lit_rgb = diff_rgb + vec3<f32>(spec) + refl_rgb;
    let fogged_rgb = mix(lit_rgb, sky_tint * 0.48, clamp(fog_factor, 0.0, 1.0));

    let final_rgb = apply_puddle_tone_clamp(fogged_rgb, uniforms.ripple_and_tone.w);
    return vec4<f32>(final_rgb, 1.0);
}
