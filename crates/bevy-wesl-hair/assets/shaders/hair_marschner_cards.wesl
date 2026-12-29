// Dual-lobe Marschner / Kajiya-Kay anisotropic hair shader authored in native
// Bevy 0.20.1 WESL module syntax.
// Pure ASCII, zero proprietary IP, portable WGSL/SPIR-V/MSL output.

import package::common_math::{
    safe_normalize_or_up,
    schlick_fresnel_scalar,
};

struct HairMaterialUniforms {
    view_proj: mat4x4<f32>,
    camera_pos_alpha_cutoff: vec4<f32>,
    light_dir_intensity: vec4<f32>,
    root_color_melanin: vec4<f32>,
    tip_color_pheomelanin: vec4<f32>,
    tint_color_scatter: vec4<f32>,
    lobe_r_params: vec4<f32>,
    lobe_trt_params: vec4<f32>,
    angel_ring_params: vec4<f32>,
    flow_strand_params: vec4<f32>,
    tone_and_misc: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: HairMaterialUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) flow_and_strand_id: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) flow_dir: vec2<f32>,
    @location(5) strand_id: f32,
    @location(6) root_to_tip: f32,
};

struct MarschnerLobes {
    lobe_r: f32,
    lobe_tt: f32,
    lobe_trt: f32,
};

struct GeometrySample {
    tangent: vec3<f32>,
    alpha: f32,
    depth_ao: f32,
    shift_jitter: f32,
};

fn hash_strand(seed: f32) -> f32 {
    return fract(sin(seed * 127.1 + 311.7) * 43758.5453);
}

fn shift_tangent(tangent: vec3<f32>, normal: vec3<f32>, shift: f32) -> vec3<f32> {
    return safe_normalize_or_up(tangent + normal * shift);
}

fn kajiya_kay_lobe(tangent: vec3<f32>, half_vec: vec3<f32>, exponent: f32) -> f32 {
    let t_dot_h = clamp(dot(tangent, half_vec), -1.0, 1.0);
    let sin_th = sqrt(max(1.0 - t_dot_h * t_dot_h, 0.0));
    let safe_exp = clamp(exponent, 1.0, 512.0);
    return pow(sin_th, safe_exp);
}

fn longitudinal_gaussian(sin_theta_h: f32, shift: f32, width: f32) -> f32 {
    let safe_w = max(width, 0.02);
    let x = (sin_theta_h - shift) / safe_w;
    return exp(-0.5 * x * x);
}

fn eval_marschner_lobes(
    tangent: vec3<f32>,
    normal: vec3<f32>,
    light_dir: vec3<f32>,
    view_dir: vec3<f32>,
    shift_jitter: f32,
) -> MarschnerLobes {
    let half_vec = safe_normalize_or_up(light_dir + view_dir);

    let r_scale = max(uniforms.lobe_r_params.x, 0.0);
    let r_exp = max(uniforms.lobe_r_params.y, 1.0);
    let r_shift = uniforms.lobe_r_params.z + shift_jitter;
    let cuticle_tilt = uniforms.lobe_r_params.w;

    let trt_scale = max(uniforms.lobe_trt_params.x, 0.0);
    let trt_exp = max(uniforms.lobe_trt_params.y, 1.0);
    let trt_shift = uniforms.lobe_trt_params.z + shift_jitter * 1.35;
    let tt_scale = max(uniforms.lobe_trt_params.w, 0.0);
    let tt_exp = max(uniforms.flow_strand_params.w, 1.0);

    // Primary cuticle specular reflection (R) shifted toward root.
    let t_r = shift_tangent(tangent, normal, r_shift - cuticle_tilt);
    let spec_r = kajiya_kay_lobe(t_r, half_vec, r_exp);
    let sin_th_r = dot(t_r, half_vec);
    let g_r = longitudinal_gaussian(sin_th_r, -cuticle_tilt * 0.5, 0.24);
    let lobe_r = r_scale * spec_r * (0.45 + 0.55 * g_r);

    // Transmitted forward scatter (TT), peaking when backlit through thin locks.
    let back_scatter = clamp(dot(view_dir, -light_dir), 0.0, 1.0);
    let t_tt = shift_tangent(tangent, normal, cuticle_tilt * 0.5 + shift_jitter * 0.5);
    let tt_long = kajiya_kay_lobe(t_tt, safe_normalize_or_up(light_dir + view_dir * 0.35), tt_exp);
    let tt_phase = pow(clamp(0.15 + 0.85 * back_scatter, 0.0, 1.0), 2.2);
    let lobe_tt = tt_scale * tt_long * tt_phase;

    // Secondary internal-bounce colored lobe (TRT) shifted opposite R.
    let t_trt = shift_tangent(tangent, normal, trt_shift + 1.5 * cuticle_tilt);
    let spec_trt = kajiya_kay_lobe(t_trt, half_vec, trt_exp);
    let sin_th_trt = dot(t_trt, half_vec);
    let g_trt = longitudinal_gaussian(sin_th_trt, cuticle_tilt * 0.75, 0.34);
    let lobe_trt = trt_scale * spec_trt * (0.40 + 0.60 * g_trt);

    var out: MarschnerLobes;
    out.lobe_r = lobe_r;
    out.lobe_tt = lobe_tt;
    out.lobe_trt = lobe_trt;
    return out;
}

@if(ANGEL_RING)
fn eval_angel_ring(
    tangent: vec3<f32>,
    normal: vec3<f32>,
    light_dir: vec3<f32>,
    view_dir: vec3<f32>,
    root_to_tip: f32,
    shift_jitter: f32,
) -> f32 {
    let intensity = max(uniforms.angel_ring_params.x, 0.0);
    let ring_shift = uniforms.angel_ring_params.y + shift_jitter * 0.4;
    let ring_exp = max(uniforms.angel_ring_params.z, 1.0);
    let wrap = clamp(uniforms.angel_ring_params.w, 0.05, 1.0);

    let half_vec = safe_normalize_or_up(light_dir + view_dir);
    let t_ring = shift_tangent(tangent, normal, ring_shift);
    let t_dot_h = clamp(dot(t_ring, half_vec), -1.0, 1.0);
    let sin_th = sqrt(max(1.0 - t_dot_h * t_dot_h, 0.0));
    let sharp_band = pow(sin_th, ring_exp);

    // Smoothly wrap ring intensity across the crown band and attenuate at roots/tips.
    let n_dot_v = clamp(abs(dot(normal, view_dir)), 0.0, 1.0);
    let crown_mask = smoothstep(0.06, 0.28, root_to_tip) * (1.0 - smoothstep(0.68, 0.96, root_to_tip));
    let view_wrap = mix(0.35, 1.0, smoothstep(0.0, wrap, n_dot_v));
    let ring_step = smoothstep(0.18, 0.72, sharp_band);
    return intensity * ring_step * crown_mask * view_wrap;
}

@else
fn eval_angel_ring(
    tangent: vec3<f32>,
    normal: vec3<f32>,
    light_dir: vec3<f32>,
    view_dir: vec3<f32>,
    root_to_tip: f32,
    shift_jitter: f32,
) -> f32 {
    let _u_t = tangent;
    let _u_n = normal;
    let _u_l = light_dir;
    let _u_v = view_dir;
    let _u_r = root_to_tip;
    let _u_s = shift_jitter;
    return 0.0;
}

@if(VOLUMETRIC_STRANDS)
fn expand_strand_vertex(position: vec3<f32>, normal: vec3<f32>, tangent: vec3<f32>, uv_x: f32) -> vec3<f32> {
    let half_width = max(uniforms.flow_strand_params.y, 0.0005) * 0.5;
    let side = safe_normalize_or_up(cross(normal, tangent));
    let centered = (uv_x - 0.5) * 2.0;
    return position + side * (centered * half_width);
}

@else
fn expand_strand_vertex(position: vec3<f32>, normal: vec3<f32>, tangent: vec3<f32>, uv_x: f32) -> vec3<f32> {
    let _u_n = normal;
    let _u_t = tangent;
    let _u_u = uv_x;
    return position;
}

@if(VOLUMETRIC_STRANDS)
fn sample_hair_geometry(in: VertexOutput) -> GeometrySample {
    let t_base = safe_normalize_or_up(in.world_tangent);
    let n_base = safe_normalize_or_up(in.world_normal);
    let b_side = safe_normalize_or_up(cross(n_base, t_base));
    let strand_rand = hash_strand(in.strand_id);

    // Volumetric ribbon profile: cylindrical normal arch across ribbon width.
    let ribbon_u = clamp((in.uv.x - 0.5) * 2.0, -1.0, 1.0);
    let radial_profile = sqrt(max(1.0 - ribbon_u * ribbon_u, 0.0));
    let fiber_twist = (strand_rand - 0.5) * 0.14;
    let twisted_t = safe_normalize_or_up(t_base + b_side * fiber_twist);
    let depth_strength = clamp(uniforms.flow_strand_params.z, 0.0, 1.0);
    let depth_ao = clamp(mix(1.0, 0.42 + 0.58 * in.root_to_tip, depth_strength), 0.15, 1.0);
    let strand_alpha = clamp(0.65 + 0.35 * radial_profile, 0.0, 1.0);

    var out: GeometrySample;
    out.tangent = twisted_t;
    out.alpha = strand_alpha;
    out.depth_ao = depth_ao * (0.72 + 0.28 * radial_profile);
    out.shift_jitter = (strand_rand - 0.5) * 0.10;
    return out;
}

@else
fn sample_hair_geometry(in: VertexOutput) -> GeometrySample {
    let t_base = safe_normalize_or_up(in.world_tangent);
    let n_base = safe_normalize_or_up(in.world_normal);
    let b_side = safe_normalize_or_up(cross(n_base, t_base));

    // Hair-card flow-map mode: decode interpolated tangent flow vector into local frame.
    let flow_strength = clamp(uniforms.flow_strand_params.x, 0.0, 1.5);
    let flow_xy = in.flow_dir * 2.0 - vec2<f32>(1.0, 1.0);
    let card_t = safe_normalize_or_up(t_base + (b_side * flow_xy.x + n_base * flow_xy.y * 0.35) * flow_strength);

    // Analytic strand comb texture along card U for crisp card alpha and anisotropy jitter.
    let comb_phase = in.uv.x * 48.0 + flow_xy.x * 2.2;
    let comb_ridge = 0.5 + 0.5 * sin(comb_phase * constants::MATH_TAU);
    let tip_taper = 1.0 - smoothstep(0.72, 1.0, in.root_to_tip);
    let card_alpha = clamp(mix(0.35, 1.0, comb_ridge) * (0.28 + 0.72 * tip_taper), 0.0, 1.0);
    let depth_strength = clamp(uniforms.flow_strand_params.z, 0.0, 1.0);
    let card_ao = clamp(mix(1.0, 0.50 + 0.50 * in.root_to_tip, depth_strength) * (0.80 + 0.20 * comb_ridge), 0.18, 1.0);

    var out: GeometrySample;
    out.tangent = card_t;
    out.alpha = card_alpha;
    out.depth_ao = card_ao;
    out.shift_jitter = (comb_ridge - 0.5) * 0.08;
    return out;
}

@if(WEBGL2_LDR)
fn apply_hair_tone_clamp(rgb: vec3<f32>, shoulder: f32) -> vec3<f32> {
    let c = max(rgb, vec3<f32>(0.0));
    let limit = clamp(shoulder, 0.1, 1.0);
    let peak = max(c.r, max(c.g, c.b));
    if (peak <= limit) {
        return c;
    }
    // Hue-preserving soft shoulder keeping maximum channel <= 1.0 on WebGL2 LDR targets.
    let compressed = limit * (peak / (peak + 0.5 * limit));
    let final_peak = min(compressed, 1.0);
    return c * (final_peak / max(peak, constants::EPSILON_DENOM));
}

@else
fn apply_hair_tone_clamp(rgb: vec3<f32>, shoulder: f32) -> vec3<f32> {
    let _u_shoulder = shoulder;
    return max(rgb, vec3<f32>(0.0));
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let n = safe_normalize_or_up(in.normal);
    let t = safe_normalize_or_up(in.tangent);
    let world_pos = expand_strand_vertex(in.position, n, t, in.uv.x);

    var out: VertexOutput;
    out.clip_position = uniforms.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.world_normal = n;
    out.world_tangent = t;
    out.uv = in.uv;
    out.flow_dir = in.flow_and_strand_id.xy;
    out.strand_id = in.flow_and_strand_id.z;
    out.root_to_tip = clamp(in.flow_and_strand_id.w, 0.0, 1.0);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let geom = sample_hair_geometry(in);
    let alpha_cutoff = clamp(uniforms.camera_pos_alpha_cutoff.w, 0.0, 1.0);
    if (geom.alpha < alpha_cutoff) {
        discard;
    }

    let n = safe_normalize_or_up(in.world_normal);
    let v_dir = safe_normalize_or_up(uniforms.camera_pos_alpha_cutoff.xyz - in.world_pos);
    let l_dir = safe_normalize_or_up(uniforms.light_dir_intensity.xyz);
    let light_intensity = max(uniforms.light_dir_intensity.w, 0.0);

    let root_rgb = max(uniforms.root_color_melanin.rgb, vec3<f32>(0.0));
    let tip_rgb = max(uniforms.tip_color_pheomelanin.rgb, vec3<f32>(0.0));
    let tint_rgb = max(uniforms.tint_color_scatter.rgb, vec3<f32>(0.0));
    let scatter_weight = clamp(uniforms.tint_color_scatter.w, 0.0, 1.0);
    let melanin = clamp(uniforms.root_color_melanin.w, 0.0, 1.0);
    let pheomelanin = clamp(uniforms.tip_color_pheomelanin.w, 0.0, 1.0);

    let base_albedo = mix(root_rgb, tip_rgb, smoothstep(0.08, 0.92, in.root_to_tip));
    let n_dot_l = dot(n, l_dir);
    let wrap_diffuse = clamp((n_dot_l + 0.55) / 1.55, 0.0, 1.0);
    let n_dot_v = clamp(abs(dot(n, v_dir)), 0.05, 1.0);
    let fresnel = schlick_fresnel_scalar(n_dot_v, 0.046);

    let lobes = eval_marschner_lobes(geom.tangent, n, l_dir, v_dir, geom.shift_jitter);
    let ring = eval_angel_ring(geom.tangent, n, l_dir, v_dir, in.root_to_tip, geom.shift_jitter);

    // Melanin darkens transmitted scatter; pheomelanin warms TRT/TT absorption tint.
    let scatter_tint = mix(base_albedo, base_albedo * tint_rgb, 0.55 + 0.35 * pheomelanin);
    let absorb_scale = mix(1.0, 0.42, melanin * 0.65);

    let exposure = max(uniforms.tone_and_misc.y, 0.05);
    let rim_boost = max(uniforms.tone_and_misc.z, 0.0);
    let ambient_fill = max(uniforms.tone_and_misc.w, 0.0);

    let diffuse_rgb = base_albedo * (wrap_diffuse * 0.85 + ambient_fill) * geom.depth_ao;
    let r_rgb = vec3<f32>(1.0) * lobes.lobe_r * (0.75 + 0.55 * fresnel);
    let tt_rgb = scatter_tint * lobes.lobe_tt * absorb_scale;
    let trt_rgb = mix(scatter_tint, tint_rgb, 0.45) * lobes.lobe_trt * (0.65 + 0.35 * scatter_weight);
    let ring_rgb = mix(vec3<f32>(1.0), tint_rgb, 0.25) * ring;
    let rim_rgb = mix(base_albedo, vec3<f32>(1.0), 0.35) * fresnel * rim_boost * geom.depth_ao;

    let hdr_rgb = (diffuse_rgb + (r_rgb + tt_rgb + trt_rgb + ring_rgb) * light_intensity + rim_rgb) * exposure;
    let final_rgb = apply_hair_tone_clamp(hdr_rgb, uniforms.tone_and_misc.x);
    return vec4<f32>(final_rgb, geom.alpha);
}
