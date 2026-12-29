// Repeating angled halftone dot / starburst comic-grid backdrop shader
// with giant watermark contrast band modulation, authored in Bevy 0.20.1 WESL syntax.
// Pure ASCII, zero proprietary IP, portable WGSL/SPIR-V/MSL output.

struct HalftoneBackdropUniforms {
    base_color: vec4<f32>,
    pattern_color: vec4<f32>,
    watermark_color: vec4<f32>,
    grid_params: vec4<f32>,
    motion_params: vec4<f32>,
};

@group(1) @binding(0)
var<uniform> material: HalftoneBackdropUniforms;

struct UiVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

struct UiVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@if(REDUCED_MOTION)
fn effective_scroll_time(time_s: f32, scroll_speed: f32) -> f32 {
    return time_s * scroll_speed * constants::REDUCED_MOTION_SPEED_SCALE;
}

@else
fn effective_scroll_time(time_s: f32, scroll_speed: f32) -> f32 {
    return time_s * scroll_speed;
}

@if(STARBURST_GRID)
fn backdrop_accent_mask(centered: vec2<f32>, drift: f32, density: f32) -> f32 {
    let angle = atan2(centered.y, centered.x);
    let ray_count = max(floor(density * 0.5), 6.0);
    let spoke = 0.5 + 0.5 * cos(angle * ray_count + drift * 0.35);
    let radial = smoothstep(0.08, 0.72, length(centered));
    return smoothstep(0.68, 0.92, spoke) * radial;
}

@else
fn backdrop_accent_mask(centered: vec2<f32>, drift: f32, density: f32) -> f32 {
    let _unused = (centered.x + centered.y) * drift * density;
    return 0.0 * _unused;
}

fn rotate2(v: vec2<f32>, angle_rad: f32) -> vec2<f32> {
    let c = cos(angle_rad);
    let s = sin(angle_rad);
    return vec2<f32>(v.x * c - v.y * s, v.x * s + v.y * c);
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
    // grid_params: x = dot_density, y = dot_angle_rad, z = dot_radius, w = split_angle_rad
    let density = max(material.grid_params.x, 4.0);
    let dot_angle = material.grid_params.y;
    let dot_radius = clamp(material.grid_params.z, 0.05, 0.48);
    let split_angle = material.grid_params.w;

    // motion_params: x = opacity, y = scroll_speed, z = time_s, w = watermark_opacity
    let opacity = clamp(material.motion_params.x, 0.0, 1.0);
    let drift = effective_scroll_time(material.motion_params.z, material.motion_params.y);
    let watermark_opacity = clamp(material.motion_params.w, 0.0, 1.0);

    let centered = in.uv - vec2<f32>(0.5, 0.5);
    let grid_uv = rotate2(centered, dot_angle) * density + vec2<f32>(drift, drift * 0.4);
    let cell = fract(grid_uv) - vec2<f32>(0.5, 0.5);

    // Subtle spatial dot-size ramp across the diagonal screen split.
    let split_uv = rotate2(centered, split_angle);
    let ramp = clamp(split_uv.x + 0.5, 0.0, 1.0);
    let local_radius = dot_radius * (0.45 + 0.55 * ramp);
    let dot_mask = 1.0 - smoothstep(local_radius - 0.04, local_radius + 0.04, length(cell));

    let starburst = backdrop_accent_mask(centered, drift, density);

    // Giant diagonal ghost-band watermark silhouette guide behind the UI stack.
    let band_coord = fract((split_uv.y + drift * 0.03) * 1.65);
    let watermark_band = smoothstep(0.18, 0.22, band_coord) * (1.0 - smoothstep(0.46, 0.50, band_coord));

    var rgb = mix(material.base_color.rgb, material.pattern_color.rgb, max(dot_mask * 0.8, starburst * 0.45) * material.pattern_color.a);
    rgb = mix(rgb, material.watermark_color.rgb, watermark_band * watermark_opacity * material.watermark_color.a);

    return vec4<f32>(rgb, opacity);
}
