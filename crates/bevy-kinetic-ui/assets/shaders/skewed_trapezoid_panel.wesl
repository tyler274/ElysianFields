// Skewed trapezoid / parallelogram UI panel shader authored in Bevy 0.20.1 WESL syntax.
// Supports horizontal shear, ragged brushstroke edge masking, crisp offset drop-backing,
// active brush sweep highlight, and 1-frame confirm inversion flash.
// Pure ASCII, zero proprietary IP, portable WGSL/SPIR-V/MSL output.

struct SkewedPanelUniforms {
    base_color: vec4<f32>,
    accent_color: vec4<f32>,
    backing_color: vec4<f32>,
    geom_params: vec4<f32>,
    brush_params: vec4<f32>,
    flash_params: vec4<f32>,
    resolution_time: vec4<f32>,
};

@group(1) @binding(0)
var<uniform> material: SkewedPanelUniforms;

struct UiVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

struct UiVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@if(BRUSH_EDGE)
fn panel_edge_roughness(uv: vec2<f32>, freq: f32, amp: f32) -> f32 {
    let w1 = sin(uv.y * freq * constants::MATH_TAU + uv.x * 7.3);
    let w2 = cos(uv.y * freq * 2.13 * constants::MATH_TAU - 1.7);
    let w3 = sin((uv.y + uv.x * 0.35) * freq * 4.07);
    return (w1 * 0.55 + w2 * 0.30 + w3 * 0.15) * amp;
}

@else
fn panel_edge_roughness(uv: vec2<f32>, freq: f32, amp: f32) -> f32 {
    let _unused = (uv.x + uv.y) * freq * amp;
    return 0.0 * _unused;
}

@if(REDUCED_MOTION)
fn effective_sweep_pos(raw_sweep: f32, time_s: f32) -> f32 {
    let _t = time_s * constants::REDUCED_MOTION_SPEED_SCALE;
    return clamp(raw_sweep + 0.0 * _t, 0.0, 1.0);
}

@else
fn effective_sweep_pos(raw_sweep: f32, time_s: f32) -> f32 {
    let shimmer = 0.015 * sin(time_s * 6.0);
    return clamp(raw_sweep + shimmer, 0.0, 1.0);
}

fn skewed_local_uv(uv: vec2<f32>, skew_x: f32, taper_y: f32) -> vec2<f32> {
    let centered = uv - vec2<f32>(0.5, 0.5);
    let sheared_x = centered.x + centered.y * skew_x;
    let taper_scale = max(1.0 - centered.y * taper_y, 0.25);
    return vec2<f32>(sheared_x / taper_scale, centered.y) + vec2<f32>(0.5, 0.5);
}

fn panel_signed_distance(suv: vec2<f32>, half_ext: vec2<f32>, edge_jitter: f32) -> f32 {
    let p = abs(suv - vec2<f32>(0.5, 0.5)) - half_ext;
    let outside = length(max(p, vec2<f32>(0.0, 0.0)));
    let inside = min(max(p.x, p.y), 0.0);
    return outside + inside + edge_jitter;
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
    // geom_params: x = skew_x, y = taper_y, z = backing_offset_x, w = backing_offset_y
    let skew_x = material.geom_params.x;
    let taper_y = material.geom_params.y;
    let back_off = material.geom_params.zw;

    // brush_params: x = noise_freq, y = noise_amp, z = sweep_progress, w = edge_softness
    let noise_freq = max(material.brush_params.x, 1.0);
    let noise_amp = clamp(material.brush_params.y, 0.0, 0.12);
    let sweep_progress = effective_sweep_pos(material.brush_params.z, material.resolution_time.z);
    let softness = max(material.brush_params.w, constants::EPSILON_DENOM);

    // flash_params: x = invert_flash (0..1), y = border_width, z = padding_x, w = padding_y
    let invert_flash = clamp(material.flash_params.x, 0.0, 1.0);
    let border_width = max(material.flash_params.y, 0.0);
    let half_ext = max(
        vec2<f32>(0.46, 0.42) - material.flash_params.zw,
        vec2<f32>(0.08, 0.08),
    );

    let fg_uv = skewed_local_uv(in.uv, skew_x, taper_y);
    let bg_uv = skewed_local_uv(in.uv - back_off, skew_x, taper_y);

    let fg_jitter = panel_edge_roughness(fg_uv, noise_freq, noise_amp);
    let bg_jitter = panel_edge_roughness(bg_uv, noise_freq, noise_amp * 0.5);

    let fg_sd = panel_signed_distance(fg_uv, half_ext, fg_jitter);
    let bg_sd = panel_signed_distance(bg_uv, half_ext, bg_jitter);

    let fg_mask = 1.0 - smoothstep(-softness, softness, fg_sd);
    let bg_mask = 1.0 - smoothstep(-softness, softness, bg_sd);

    // Active brushstroke sweep travels left-to-right across the skewed panel.
    let sweep_front = sweep_progress * 1.25 - 0.1;
    let sweep_feather = 0.08 + noise_amp * 0.5;
    let sweep_mask = 1.0 - smoothstep(sweep_front - sweep_feather, sweep_front + sweep_feather, fg_uv.x + fg_jitter * 1.5);

    let border_mask = (1.0 - smoothstep(0.0, softness, abs(fg_sd + border_width * 0.5) - border_width * 0.5)) * fg_mask;

    var fg_rgb = mix(material.base_color.rgb, material.accent_color.rgb, sweep_mask * material.accent_color.a);
    fg_rgb = mix(fg_rgb, material.accent_color.rgb, border_mask * 0.85);

    // 1-frame confirm inversion flash swaps light/dark values crisply.
    let inverted_rgb = vec3<f32>(1.0, 1.0, 1.0) - fg_rgb;
    fg_rgb = mix(fg_rgb, inverted_rgb, invert_flash);

    let bg_alpha = bg_mask * material.backing_color.a * (1.0 - fg_mask);
    let fg_alpha = fg_mask * material.base_color.a;
    let out_alpha = clamp(fg_alpha + bg_alpha, 0.0, 1.0);

    var out_rgb = material.backing_color.rgb * bg_alpha + fg_rgb * fg_alpha;
    if (out_alpha > constants::EPSILON_DENOM) {
        out_rgb = out_rgb / out_alpha;
    }

    return vec4<f32>(out_rgb, out_alpha);
}
