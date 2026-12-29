// Diagonal shard / brushstroke screen-space transition wipe shader
// authored in Bevy 0.20.1 WESL syntax.
// Pure ASCII, zero proprietary IP, portable WGSL/SPIR-V/MSL output.

struct KineticWipeUniforms {
    primary_color: vec4<f32>,
    edge_color: vec4<f32>,
    wipe_params: vec4<f32>,
    flash_params: vec4<f32>,
};

@group(1) @binding(0)
var<uniform> material: KineticWipeUniforms;

struct UiVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

struct UiVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@if(BRUSH_SHARD)
fn shard_edge_offset(perp_coord: f32, jag_freq: f32, jag_amp: f32) -> f32 {
    let ridge = abs(fract(perp_coord * jag_freq) - 0.5) * 2.0 - 0.5;
    let brush = sin(perp_coord * jag_freq * constants::MATH_TAU * 0.75) * 0.4;
    return (ridge * 0.65 + brush * 0.35) * jag_amp;
}

@else
fn shard_edge_offset(perp_coord: f32, jag_freq: f32, jag_amp: f32) -> f32 {
    let _unused = perp_coord * jag_freq * jag_amp;
    return 0.0 * _unused;
}

@if(REDUCED_MOTION)
fn effective_wipe_progress(raw_progress: f32) -> f32 {
    // Under reduced motion, collapse mid-sweep travel into a clean binary cut/fade.
    return clamp(smoothstep(0.35, 0.65, raw_progress), 0.0, 1.0);
}

@else
fn effective_wipe_progress(raw_progress: f32) -> f32 {
    return clamp(raw_progress, 0.0, 1.0);
}

@vertex
fn vs_main(in: UiVertexInput) -> UiVertexOutput {
    var out: UiVertexOutput;
    out.clip_position = vec4<f32>(in.position, 1.0);
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: UiVertexOutput) -> @location(0) vec4<f32> {
    // wipe_params: x = progress (0..1), y = angle_rad, z = edge_band, w = feather
    let progress = effective_wipe_progress(material.wipe_params.x);
    let angle_rad = material.wipe_params.y;
    let edge_band = clamp(material.wipe_params.z, 0.0, 0.25);
    let feather = max(material.wipe_params.w, constants::EPSILON_DENOM);

    // flash_params: x = invert_flash (0..1), y = jag_freq, z = jag_amp, w = direction_sign
    let invert_flash = clamp(material.flash_params.x, 0.0, 1.0);
    let jag_freq = max(material.flash_params.y, 1.0);
    let jag_amp = clamp(material.flash_params.z, 0.0, 0.2);
    let dir_sign = select(1.0, -1.0, material.flash_params.w < 0.0);

    let centered = in.uv - vec2<f32>(0.5, 0.5);
    let ca = cos(angle_rad);
    let sa = sin(angle_rad);
    let axis = vec2<f32>(ca, sa) * dir_sign;
    let perp = vec2<f32>(-sa, ca);

    let proj = dot(centered, axis);
    let ortho = dot(centered, perp);
    let max_span = 0.5 * (abs(ca) + abs(sa));

    let jag = shard_edge_offset(ortho, jag_freq, jag_amp);
    let norm_coord = (proj / max(max_span, constants::EPSILON_DENOM)) * 0.5 + 0.5;
    let threshold = mix(-edge_band - jag_amp - feather, 1.0 + edge_band + jag_amp + feather, progress);

    let delta = threshold - (norm_coord + jag);
    let body_mask = smoothstep(-feather, feather, delta);
    let band_mask = smoothstep(-feather, feather, delta + edge_band) - body_mask;

    let base_rgb = mix(material.primary_color.rgb, material.edge_color.rgb, clamp(band_mask, 0.0, 1.0));
    let flash_rgb = vec3<f32>(1.0, 1.0, 1.0) - base_rgb;
    let final_rgb = mix(base_rgb, flash_rgb, invert_flash);

    let wipe_alpha = clamp((body_mask + band_mask) * material.primary_color.a, 0.0, 1.0);
    let final_alpha = max(wipe_alpha, invert_flash);
    return vec4<f32>(final_rgb, final_alpha);
}
