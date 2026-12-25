struct HologramUniforms {
    base_tint: vec4<f32>,
    rim_color: vec4<f32>,
    time_secs: f32,
    rise_progress: f32,
    scanline_density: f32,
    fresnel_power: f32,
};

@group(0) @binding(0)
var<uniform> uniforms: HologramUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) view_dir: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) height_ratio: f32,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let progress = clamp(uniforms.rise_progress, 0.0, 1.0);
    let flicker = sin(in.position.y * 28.0 + uniforms.time_secs * 18.0) * 0.008 * (1.0 - progress);
    let lifted = vec3<f32>(
        in.position.x + flicker,
        mix(-0.35, 0.0, progress) + in.position.y,
        in.position.z,
    );
    out.clip_position = vec4<f32>(lifted, 1.0);
    out.world_normal = normalize(in.normal);
    out.view_dir = normalize(vec3<f32>(0.0, 0.15, 1.0) - lifted);
    out.uv = in.uv;
    out.height_ratio = clamp(in.uv.y, 0.0, 1.0);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let progress = clamp(uniforms.rise_progress, 0.0, 1.0);
    if (in.height_ratio > progress) {
        discard;
    }

    let ndotv = clamp(dot(normalize(in.world_normal), normalize(in.view_dir)), 0.0, 1.0);
    let fresnel = pow(1.0 - ndotv, max(uniforms.fresnel_power, 0.5));

    let scanline = 0.72 + 0.28 * sin(in.uv.y * uniforms.scanline_density - uniforms.time_secs * 10.0);
    let dissolve_band = smoothstep(0.08, 0.0, abs(in.height_ratio - progress));
    let shimmer = 0.92 + 0.08 * sin(uniforms.time_secs * 32.0 + in.uv.x * 12.0);

    let core_rgb = uniforms.base_tint.rgb * scanline * shimmer;
    let rim_rgb = uniforms.rim_color.rgb * (fresnel * 1.45 + dissolve_band * 2.0);
    let alpha = clamp((0.35 + fresnel * 0.55 + dissolve_band * 0.65) * uniforms.base_tint.a, 0.0, 1.0);

    return vec4<f32>(core_rgb + rim_rgb, alpha);
}
