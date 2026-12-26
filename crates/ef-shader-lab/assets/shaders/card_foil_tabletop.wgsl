// Iridescent holographic foil, Fresnel rim, and recessed card-frame PBR shader
// for 3D tabletop collectible cards.

struct CardFoilUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec3<f32>,
    foil_intensity: f32,
    light_dir: vec3<f32>,
    roughness: f32,
    base_art_tint: vec3<f32>,
    hue_shift: f32,
    frame_color: vec3<f32>,
    recess_depth: f32,
    frame_width: f32,
    rim_power: f32,
    time_secs: f32,
    finish_mode: u32,
};

@group(0) @binding(0)
var<uniform> uniforms: CardFoilUniforms;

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

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = uniforms.view_proj * vec4<f32>(in.position, 1.0);
    out.world_pos = in.position;
    out.world_normal = normalize(in.normal);
    out.world_tangent = normalize(in.tangent);
    out.uv = in.uv;
    return out;
}

fn spectral_iridescence(phase: f32) -> vec3<f32> {
    let tau = 6.2831853;
    let rgb = 0.5 + 0.5 * cos(tau * (phase + vec3<f32>(0.0, 0.3333, 0.6667)));
    return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn ggx_distribution(ndoth: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let denom = ndoth * ndoth * (a2 - 1.0) + 1.0;
    return a2 / max(3.1415926 * denom * denom, 0.0001);
}

fn schlick_fresnel(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let n_base = normalize(in.world_normal);
    let t = normalize(in.world_tangent);
    let b = normalize(cross(n_base, t));
    let v_dir = normalize(uniforms.camera_pos - in.world_pos);
    let l_dir = normalize(uniforms.light_dir);
    let h_dir = normalize(l_dir + v_dir);

    // Compute signed distance inside the card frame border to identify the recessed art well.
    let border = clamp(uniforms.frame_width, 0.02, 0.25);
    let edge_dist = min(min(in.uv.x, 1.0 - in.uv.x), min(in.uv.y, 1.0 - in.uv.y));
    let is_well = smoothstep(border - 0.01, border + 0.015, edge_dist);
    let bevel_mask = smoothstep(0.0, 0.025, abs(edge_dist - border));

    // Apply subtle parallax shift inside the recessed well.
    let view_tangent = vec2<f32>(dot(v_dir, t), dot(v_dir, b));
    let parallax_uv = in.uv - view_tangent * (clamp(uniforms.recess_depth, 0.0, 0.08) * is_well);

    // Micro-bevel normal tilting around the recessed frame perimeter.
    let bevel_sign_x = select(-1.0, 1.0, in.uv.x < 0.5);
    let bevel_sign_y = select(-1.0, 1.0, in.uv.y < 0.5);
    let bevel_strength = (1.0 - bevel_mask) * 0.28;
    let n = normalize(n_base + t * (bevel_sign_x * bevel_strength) + b * (bevel_sign_y * bevel_strength));

    let ndotv = clamp(dot(n, v_dir), 0.02, 1.0);
    let ndotl = max(dot(n, l_dir), 0.0);
    let ndoth = max(dot(n, h_dir), 0.0);

    // Fine brushed holographic diffraction grating.
    let grating = sin(parallax_uv.x * 180.0 + parallax_uv.y * 120.0 + uniforms.time_secs * 0.7);
    let sparkle = 0.5 + 0.5 * sin(parallax_uv.x * 340.0) * cos(parallax_uv.y * 290.0);
    let finish_scale = select(0.18, 1.0, uniforms.finish_mode >= 2u);
    let foil_phase = uniforms.hue_shift + ndotv * 1.45 + dot(t, h_dir) * 0.85 + grating * 0.08;
    let rainbow = spectral_iridescence(foil_phase);

    let alpha_rough = max(uniforms.roughness * uniforms.roughness, 0.02);
    let d_term = ggx_distribution(ndoth, alpha_rough);
    let f0 = mix(vec3<f32>(0.04), rainbow, clamp(uniforms.foil_intensity * finish_scale, 0.0, 1.0));
    let fresnel = schlick_fresnel(ndotv, f0);
    let spec_rgb = fresnel * d_term * ndotl * 0.35;

    let recess_ao = mix(0.68, 1.0, bevel_mask);
    let well_diffuse = uniforms.base_art_tint * (0.28 + 0.72 * ndotl) * recess_ao;
    let frame_diffuse = uniforms.frame_color * (0.25 + 0.75 * ndotl);
    let base_rgb = mix(frame_diffuse, well_diffuse, is_well);

    let rim = pow(clamp(1.0 - ndotv, 0.0, 1.0), max(uniforms.rim_power, 1.0));
    let foil_sheen = rainbow * clamp(uniforms.foil_intensity, 0.0, 1.5) * finish_scale
        * (0.35 + 0.65 * sparkle) * (is_well * 0.85 + 0.15);
    let rim_rgb = mix(uniforms.frame_color, rainbow, 0.65) * rim * (0.5 + 0.5 * finish_scale);

    let final_rgb = base_rgb + foil_sheen * (0.22 + 0.55 * rim) + spec_rgb + rim_rgb * 0.55;
    return vec4<f32>(final_rgb, 1.0);
}
