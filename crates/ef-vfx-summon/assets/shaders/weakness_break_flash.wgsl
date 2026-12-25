struct WeaknessBreakUniforms {
    element_color: vec4<f32>,
    flash_intensity: f32,
    shatter_progress: f32,
    shard_count: f32,
    aspect_ratio: f32,
};

@group(0) @binding(0)
var<uniform> uniforms: WeaknessBreakUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = vec4<f32>(in.position, 1.0);
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = vec2<f32>((in.uv.x - 0.5) * max(uniforms.aspect_ratio, 0.1), in.uv.y - 0.5);
    let radius = length(p);
    let angle = atan2(p.y, p.x);

    let progress = clamp(uniforms.shatter_progress, 0.0, 1.0);
    let shards = max(uniforms.shard_count, 3.0);
    let sector = abs(fract((angle / 6.2831853 + 0.5) * shards) - 0.5);
    let crack = smoothstep(0.06, 0.005, sector) * smoothstep(0.0, 0.12, radius);

    let shock_radius = mix(0.05, 0.95, progress);
    let shock_ring = smoothstep(0.075, 0.0, abs(radius - shock_radius));

    let decay = (1.0 - progress) * (1.0 - progress);
    let flash_core = exp(-radius * 4.5) * decay * uniforms.flash_intensity;
    let energy = clamp(flash_core + (crack * 0.85 + shock_ring * 1.35) * decay * uniforms.flash_intensity, 0.0, 4.0);

    let white_hot = vec3<f32>(1.0, 1.0, 1.0);
    let rgb = mix(uniforms.element_color.rgb, white_hot, clamp(shock_ring * 0.5 + flash_core * 0.4, 0.0, 1.0)) * energy;
    let alpha = clamp(energy * uniforms.element_color.a, 0.0, 1.0);

    return vec4<f32>(rgb, alpha);
}
