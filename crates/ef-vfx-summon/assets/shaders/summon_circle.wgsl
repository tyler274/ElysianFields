struct SummonCircleUniforms {
    path_color: vec4<f32>,
    secondary_color: vec4<f32>,
    time_secs: f32,
    pulse_speed: f32,
    progress: f32,
    ring_radius: f32,
};

@group(0) @binding(0)
var<uniform> uniforms: SummonCircleUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local_pos: vec2<f32>,
};

fn rotate_2d(p: vec2<f32>, angle: f32) -> vec2<f32> {
    let s = sin(angle);
    let c = cos(angle);
    return vec2<f32>(c * p.x - s * p.y, s * p.x + c * p.y);
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let expand = mix(0.25, 1.0, clamp(uniforms.progress, 0.0, 1.0));
    let scaled_xy = in.position.xz * expand;
    let spun = rotate_2d(scaled_xy, uniforms.time_secs * 0.65);
    out.clip_position = vec4<f32>(spun.x, in.position.y, spun.y, 1.0);
    out.uv = in.uv;
    out.local_pos = spun;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let centered = in.uv * 2.0 - vec2<f32>(1.0, 1.0);
    let dist = length(centered);
    let angle = atan2(centered.y, centered.x);

    let outer_ring = smoothstep(0.035, 0.0, abs(dist - uniforms.ring_radius));
    let inner_ring = smoothstep(0.025, 0.0, abs(dist - uniforms.ring_radius * 0.62));

    let glyph_wave = 0.5 + 0.5 * sin(angle * 10.0 + uniforms.time_secs * 2.4);
    let rune_band = smoothstep(0.06, 0.01, abs(dist - uniforms.ring_radius * 0.81)) * smoothstep(0.55, 0.9, glyph_wave);

    let pulse_radius = fract(uniforms.time_secs * uniforms.pulse_speed) * uniforms.ring_radius;
    let radial_pulse = smoothstep(0.09, 0.0, abs(dist - pulse_radius)) * (1.0 - dist);

    let edge_fade = 1.0 - smoothstep(uniforms.ring_radius + 0.05, uniforms.ring_radius + 0.2, dist);
    let intensity = clamp(outer_ring * 1.4 + inner_ring * 0.95 + rune_band * 1.2 + radial_pulse * 0.85, 0.0, 2.5);

    let rgb = mix(uniforms.secondary_color.rgb, uniforms.path_color.rgb, clamp(outer_ring + radial_pulse, 0.0, 1.0))
        * intensity;
    let alpha = clamp((outer_ring + inner_ring + rune_band + radial_pulse) * edge_fade * uniforms.progress, 0.0, 1.0);

    return vec4<f32>(rgb, alpha);
}
