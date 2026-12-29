// Dynamic character wetness, gravity-projected rivulets, neckline drip handoff,
// Lagarde porosity-aware cloth darkening, and satin boning clearcoat shader
// authored in native Bevy 0.20.1 WESL module syntax.
// Pure ASCII, zero proprietary IP, portable WGSL/SPIR-V/MSL output.

import package::common_math::{
    safe_normalize_or_up,
    schlick_fresnel_scalar,
    ggx_distribution,
};

struct WetnessMaterialUniforms {
    view_proj: mat4x4<f32>,
    camera_pos_time: vec4<f32>,
    light_dir_intensity: vec4<f32>,
    base_albedo_wetness: vec4<f32>,
    coat_params: vec4<f32>,
    rivulet_params: vec4<f32>,
    anatomy_params: vec4<f32>,
    cloth_params: vec4<f32>,
    satin_params: vec4<f32>,
    sheer_and_tone: vec4<f32>,
    gravity_dir_strength: vec4<f32>,
    tint_and_rim: vec4<f32>,
    face_bounds_and_neckline: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: WetnessMaterialUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) anatomy_masks: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) anatomy_masks: vec4<f32>,
};

struct RivuletSample {
    droplet: f32,
    wake: f32,
    slope_u: f32,
    slope_v: f32,
};

struct SurfaceResponse {
    diffuse_rgb: vec3<f32>,
    specular_rgb: vec3<f32>,
    sheer_boost: f32,
};

fn hash21(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let d = dot(q, q + vec2<f32>(45.32, 45.32));
    return fract((q.x + d) * (q.y + d));
}

fn ior_to_f0(ior: f32) -> f32 {
    let safe_ior = clamp(ior, 1.0, 2.5);
    let r = (safe_ior - 1.0) / (safe_ior + 1.0);
    return r * r;
}

fn gravity_tangent_dir(normal: vec3<f32>, gravity_dir: vec3<f32>) -> vec3<f32> {
    let n = safe_normalize_or_up(normal);
    let g = safe_normalize_or_up(gravity_dir);
    let proj = g - n * dot(g, n);
    let len_sq = dot(proj, proj);
    if (len_sq <= constants::EPSILON_DENOM) {
        return vec3<f32>(0.0, -1.0, 0.0);
    }
    return proj * inverseSqrt(len_sq);
}

fn eval_face_wetness_mask(raw_wetness: f32, face_region: f32, suppression: f32) -> f32 {
    let w = clamp(raw_wetness, 0.0, 1.0);
    let face = clamp(face_region, 0.0, 1.0);
    let sup = clamp(suppression, 0.0, 1.0);
    return w * clamp(1.0 - face * sup, 0.0, 1.0);
}

fn eval_concavity_pool(clavicle_mask: f32, cleavage_mask: f32) -> f32 {
    let clav = clamp(clavicle_mask, 0.0, 1.0) * max(uniforms.anatomy_params.x, 0.0);
    let cleav = clamp(cleavage_mask, 0.0, 1.0) * max(uniforms.anatomy_params.y, 0.0);
    return clamp(clav + cleav, 0.0, 1.0);
}

fn eval_rivulet_field(
    uv: vec2<f32>,
    normal: vec3<f32>,
    tangent: vec3<f32>,
    time_secs: f32,
    wetness: f32,
) -> RivuletSample {
    let speed = max(uniforms.rivulet_params.x, 0.0);
    let density = max(uniforms.rivulet_params.y, 1.0);
    let droplet_size = clamp(uniforms.rivulet_params.z, 0.05, 0.48);
    let g_strength = clamp(uniforms.gravity_dir_strength.w, 0.0, 2.0);
    let g_tan = gravity_tangent_dir(normal, uniforms.gravity_dir_strength.xyz);
    let b_tan = safe_normalize_or_up(cross(normal, tangent));

    let flow_u = dot(g_tan, tangent);
    let flow_v = dot(g_tan, b_tan);
    let down_coord = uv.y * (0.65 + 0.35 * abs(flow_v)) + uv.x * flow_u * 0.35;
    let lane_coord = uv.x * density + uv.y * flow_u * 0.5;

    let lane_id = floor(lane_coord);
    let lane_phase = hash21(vec2<f32>(lane_id, 7.13));
    let lane_local_x = fract(lane_coord) - 0.5;
    let meander = sin(down_coord * 14.0 + lane_phase * constants::MATH_TAU) * 0.14;
    let dx = lane_local_x - meander;

    let scroll = down_coord * (density * 0.45) - time_secs * speed * (0.55 + 0.45 * lane_phase) * max(g_strength, 0.2) + lane_phase * 5.0;
    let cell_y = fract(scroll);
    let dy = cell_y - 0.72;

    let head_dist = sqrt(dx * dx + (dy * 1.45) * (dy * 1.45));
    let head = 1.0 - smoothstep(droplet_size * 0.35, droplet_size, head_dist);
    let trail_width = droplet_size * 0.42;
    let trail_len = 1.0 - smoothstep(0.05, 0.72, max(0.72 - cell_y, 0.0));
    let trail_active = select(0.0, 1.0, cell_y < 0.72);
    let wake = (1.0 - smoothstep(0.0, trail_width, abs(dx))) * trail_len * trail_active;

    let gate = smoothstep(0.12, 0.78, wetness);
    var out: RivuletSample;
    out.droplet = head * gate;
    out.wake = wake * gate;
    out.slope_u = clamp(-dx * head * 3.2, -1.0, 1.0);
    out.slope_v = clamp(-dy * head * 3.2, -1.0, 1.0);
    return out;
}

fn eval_neckline_drip_handoff(uv_v: f32, upper_rivulet_flow: f32) -> f32 {
    let neckline_v = uniforms.face_bounds_and_neckline.z;
    let band = max(uniforms.face_bounds_and_neckline.w, 0.02);
    let handoff_gain = max(uniforms.anatomy_params.z, 0.0);
    let below_neck = smoothstep(neckline_v - band, neckline_v + band * 0.25, uv_v);
    let wick_decay = exp(-max(uv_v - neckline_v, 0.0) / max(band * 2.8, 0.04));
    return clamp(upper_rivulet_flow * handoff_gain * below_neck * wick_decay, 0.0, 1.0);
}

fn eval_luminance(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn boost_saturation(rgb: vec3<f32>, factor: f32) -> vec3<f32> {
    let lum = eval_luminance(rgb);
    return max(vec3<f32>(lum) + (rgb - vec3<f32>(lum)) * factor, vec3<f32>(0.0));
}

@if(SKIN_MODE)
fn eval_skin_clearcoat(
    base_rgb: vec3<f32>,
    n: vec3<f32>,
    t: vec3<f32>,
    l_dir: vec3<f32>,
    v_dir: vec3<f32>,
    uv: vec2<f32>,
    anatomy_masks: vec4<f32>,
    riv: RivuletSample,
    skin_wetness: f32,
) -> SurfaceResponse {
    let pool = eval_concavity_pool(anatomy_masks.y, anatomy_masks.z);
    let film = clamp(skin_wetness * (0.65 + 0.35 * pool) + riv.droplet * 0.45 + riv.wake * 0.25, 0.0, 1.0);

    // Subtle micro-normal specular breakup along upper chest and bust curve.
    let micro_amp = clamp(uniforms.anatomy_params.w, 0.0, 0.35);
    let micro_wave = sin(uv.x * 64.0 + uv.y * 19.0) * cos(uv.y * 52.0 - uv.x * 13.0);
    let b_vec = safe_normalize_or_up(cross(n, t));
    let n_coat = safe_normalize_or_up(
        n + t * (riv.slope_u * 0.45 + micro_wave * micro_amp)
          + b_vec * (riv.slope_v * 0.45 - micro_wave * micro_amp * 0.6)
    );

    let h_dir = safe_normalize_or_up(l_dir + v_dir);
    let n_dot_l = dot(n, l_dir);
    let cel_wrap = clamp((n_dot_l + 0.50) / 1.50, 0.0, 1.0);
    let n_dot_v = clamp(abs(dot(n_coat, v_dir)), 0.04, 1.0);
    let n_dot_h = max(dot(n_coat, h_dir), 0.0);

    let base_rough = max(uniforms.coat_params.y, 0.035);
    let wake_rough = max(uniforms.rivulet_params.w, 0.025);
    let eff_rough = clamp(mix(mix(0.68, base_rough, film), wake_rough, clamp(riv.droplet + riv.wake * 0.6, 0.0, 1.0)), 0.025, 0.9);
    let alpha = eff_rough * eff_rough;

    let f0 = ior_to_f0(uniforms.coat_params.x);
    let fresnel = schlick_fresnel_scalar(n_dot_v, f0);
    let ndf = ggx_distribution(n_dot_h, alpha);
    let coat_energy = ndf * fresnel * film * (0.55 + 0.45 * uniforms.coat_params.z + 0.35 * pool);

    // Keep face diffuse soft and cel-friendly while upper body gains crisp wet film.
    let skin_diff = base_rgb * (0.24 + 0.76 * cel_wrap) * mix(1.0, 0.88, film * 0.45);
    let spec_tint = mix(vec3<f32>(1.0), uniforms.tint_and_rim.rgb, 0.22);

    var out: SurfaceResponse;
    out.diffuse_rgb = skin_diff;
    out.specular_rgb = spec_tint * coat_energy;
    out.sheer_boost = 0.0;
    return out;
}

@else
fn eval_skin_clearcoat(
    base_rgb: vec3<f32>,
    n: vec3<f32>,
    t: vec3<f32>,
    l_dir: vec3<f32>,
    v_dir: vec3<f32>,
    uv: vec2<f32>,
    anatomy_masks: vec4<f32>,
    riv: RivuletSample,
    skin_wetness: f32,
) -> SurfaceResponse {
    let _u_b = base_rgb;
    let _u_n = n;
    let _u_t = t;
    let _u_l = l_dir;
    let _u_v = v_dir;
    let _u_uv = uv;
    let _u_m = anatomy_masks;
    let _u_r = riv;
    let _u_w = skin_wetness;
    var out: SurfaceResponse;
    out.diffuse_rgb = vec3<f32>(0.0);
    out.specular_rgb = vec3<f32>(0.0);
    out.sheer_boost = 0.0;
    return out;
}

@if(POROUS_CLOTH)
fn eval_porous_cloth_response(
    base_rgb: vec3<f32>,
    n: vec3<f32>,
    l_dir: vec3<f32>,
    v_dir: vec3<f32>,
    wetness: f32,
    drip_in: f32,
) -> SurfaceResponse {
    let porosity = clamp(uniforms.cloth_params.x, 0.0, 1.0);
    let dark_floor = clamp(uniforms.cloth_params.y, 0.12, 1.0);
    let sat_boost = max(uniforms.cloth_params.z, 0.0);
    let sheen_str = max(uniforms.cloth_params.w, 0.0);
    let local_w = clamp(wetness + drip_in * 0.55, 0.0, 1.0);

    // Lagarde porosity darkening and internal-scatter saturation lift.
    let dark_scale = mix(1.0, dark_floor, local_w * porosity);
    let sat_factor = 1.0 + sat_boost * local_w * porosity;
    let wet_albedo = boost_saturation(base_rgb, sat_factor) * dark_scale;

    let n_dot_l = max(dot(n, l_dir), 0.0);
    let n_dot_v = clamp(abs(dot(n, v_dir)), 0.05, 1.0);
    let grazing = pow(clamp(1.0 - n_dot_v, 0.0, 1.0), 2.4);
    let damp_sheen = grazing * sheen_str * (0.25 + 0.75 * local_w);
    let fresnel = schlick_fresnel_scalar(n_dot_v, ior_to_f0(uniforms.coat_params.x));
    let sheer_hook = clamp(uniforms.sheer_and_tone.x, 0.0, 1.0) * local_w * porosity;

    var out: SurfaceResponse;
    out.diffuse_rgb = wet_albedo * (0.22 + 0.78 * n_dot_l);
    out.specular_rgb = mix(wet_albedo, vec3<f32>(1.0), 0.55) * (damp_sheen + fresnel * 0.25 * local_w);
    out.sheer_boost = sheer_hook;
    return out;
}

@else
fn eval_porous_cloth_response(
    base_rgb: vec3<f32>,
    n: vec3<f32>,
    l_dir: vec3<f32>,
    v_dir: vec3<f32>,
    wetness: f32,
    drip_in: f32,
) -> SurfaceResponse {
    let _u_b = base_rgb;
    let _u_n = n;
    let _u_l = l_dir;
    let _u_v = v_dir;
    let _u_w = wetness;
    let _u_d = drip_in;
    var out: SurfaceResponse;
    out.diffuse_rgb = vec3<f32>(0.0);
    out.specular_rgb = vec3<f32>(0.0);
    out.sheer_boost = 0.0;
    return out;
}

@if(SATIN_BONING)
fn eval_satin_boning_response(
    base_rgb: vec3<f32>,
    n: vec3<f32>,
    t: vec3<f32>,
    l_dir: vec3<f32>,
    v_dir: vec3<f32>,
    uv: vec2<f32>,
    wetness: f32,
    drip_in: f32,
) -> SurfaceResponse {
    let rib_freq = max(uniforms.satin_params.x, 1.0);
    let spec_int = max(uniforms.satin_params.y, 0.0);
    let boning_rough = clamp(uniforms.satin_params.z, 0.03, 0.5);
    let seam_sharp = max(uniforms.satin_params.w, 1.0);
    let local_w = clamp(wetness + drip_in * 0.65, 0.0, 1.0);

    // Vertical structural boning channels creating sharp wet specular ribs.
    let rib_wave = cos(uv.x * rib_freq * constants::MATH_TAU);
    let rib_mask = pow(clamp(0.5 + 0.5 * rib_wave, 0.0, 1.0), seam_sharp);
    let rib_slope = -sin(uv.x * rib_freq * constants::MATH_TAU);
    let n_rib = safe_normalize_or_up(n + t * (rib_slope * 0.24));

    let h_dir = safe_normalize_or_up(l_dir + v_dir);
    let n_dot_l = max(dot(n_rib, l_dir), 0.0);
    let n_dot_v = clamp(abs(dot(n_rib, v_dir)), 0.04, 1.0);
    let n_dot_h = max(dot(n_rib, h_dir), 0.0);

    let eff_rough = mix(boning_rough * 1.65, boning_rough * 0.62, local_w);
    let alpha = eff_rough * eff_rough;
    let f0 = max(ior_to_f0(uniforms.coat_params.x), 0.04);
    let fresnel = schlick_fresnel_scalar(n_dot_v, f0);
    let ndf = ggx_distribution(n_dot_h, alpha);
    let rib_spec = ndf * fresnel * spec_int * (0.35 + 1.35 * rib_mask) * (0.30 + 0.70 * local_w);

    // Soaked dark satin/leather loses diffuse lift so sharp wet highlights pop.
    let soaked_diff = base_rgb * mix(1.0, 0.28, local_w) * (0.18 + 0.82 * n_dot_l);

    var out: SurfaceResponse;
    out.diffuse_rgb = soaked_diff;
    out.specular_rgb = mix(vec3<f32>(1.0), uniforms.tint_and_rim.rgb, 0.18) * rib_spec;
    out.sheer_boost = 0.0;
    return out;
}

@else
fn eval_satin_boning_response(
    base_rgb: vec3<f32>,
    n: vec3<f32>,
    t: vec3<f32>,
    l_dir: vec3<f32>,
    v_dir: vec3<f32>,
    uv: vec2<f32>,
    wetness: f32,
    drip_in: f32,
) -> SurfaceResponse {
    let _u_b = base_rgb;
    let _u_n = n;
    let _u_t = t;
    let _u_l = l_dir;
    let _u_v = v_dir;
    let _u_uv = uv;
    let _u_w = wetness;
    let _u_d = drip_in;
    var out: SurfaceResponse;
    out.diffuse_rgb = vec3<f32>(0.0);
    out.specular_rgb = vec3<f32>(0.0);
    out.sheer_boost = 0.0;
    return out;
}

@if(WEBGL2_LDR)
fn apply_wetness_tone_clamp(rgb: vec3<f32>, shoulder: f32) -> vec3<f32> {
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
fn apply_wetness_tone_clamp(rgb: vec3<f32>, shoulder: f32) -> vec3<f32> {
    let _u_shoulder = shoulder;
    return max(rgb, vec3<f32>(0.0));
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let n = safe_normalize_or_up(in.normal);
    let t = safe_normalize_or_up(in.tangent);

    var out: VertexOutput;
    out.clip_position = uniforms.view_proj * vec4<f32>(in.position, 1.0);
    out.world_pos = in.position;
    out.world_normal = n;
    out.world_tangent = t;
    out.uv = in.uv;
    out.anatomy_masks = in.anatomy_masks;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = safe_normalize_or_up(in.world_normal);
    let t = safe_normalize_or_up(in.world_tangent);
    let v_dir = safe_normalize_or_up(uniforms.camera_pos_time.xyz - in.world_pos);
    let l_dir = safe_normalize_or_up(uniforms.light_dir_intensity.xyz);
    let time_secs = uniforms.camera_pos_time.w;
    let light_intensity = max(uniforms.light_dir_intensity.w, 0.0);

    let base_rgb = max(uniforms.base_albedo_wetness.rgb, vec3<f32>(0.0));
    let raw_wetness = clamp(uniforms.base_albedo_wetness.w, 0.0, 1.0);
    let face_wetness = eval_face_wetness_mask(raw_wetness, in.anatomy_masks.x, uniforms.coat_params.w);

    let riv = eval_rivulet_field(in.uv, n, t, time_secs, face_wetness);
    let neckline_drip = eval_neckline_drip_handoff(in.uv.y, riv.droplet * 0.8 + riv.wake * 0.45);
    let garment_blend = clamp(in.anatomy_masks.w, 0.0, 1.0);

    let skin_resp = eval_skin_clearcoat(base_rgb, n, t, l_dir, v_dir, in.uv, in.anatomy_masks, riv, face_wetness);
    let cloth_resp = eval_porous_cloth_response(base_rgb, n, l_dir, v_dir, raw_wetness, neckline_drip);
    let satin_resp = eval_satin_boning_response(base_rgb, n, t, l_dir, v_dir, in.uv, raw_wetness, neckline_drip);

    let skin_energy = skin_resp.diffuse_rgb + skin_resp.specular_rgb * light_intensity;
    let cloth_energy = cloth_resp.diffuse_rgb + cloth_resp.specular_rgb * light_intensity;
    let satin_energy = satin_resp.diffuse_rgb + satin_resp.specular_rgb * light_intensity;

    let combined_garment = cloth_energy + satin_energy;
    let fallback_diff = base_rgb * (0.20 + 0.80 * max(dot(n, l_dir), 0.0));
    let total_raw = mix(skin_energy, combined_garment, garment_blend);
    let active_mag = max(max(total_raw.r, total_raw.g), total_raw.b);
    let shaded_rgb = select(fallback_diff, total_raw, active_mag > constants::EPSILON_DENOM);

    let n_dot_v = clamp(abs(dot(n, v_dir)), 0.05, 1.0);
    let rim = schlick_fresnel_scalar(n_dot_v, ior_to_f0(uniforms.coat_params.x)) * max(uniforms.tint_and_rim.w, 0.0);
    let ambient = base_rgb * max(uniforms.sheer_and_tone.w, 0.0);
    let exposure = max(uniforms.sheer_and_tone.z, 0.05);

    let hdr_rgb = (shaded_rgb + ambient + uniforms.tint_and_rim.rgb * rim * (0.35 + 0.65 * face_wetness)) * exposure;
    let final_rgb = apply_wetness_tone_clamp(hdr_rgb, uniforms.sheer_and_tone.y);
    let out_alpha = clamp(1.0 - cloth_resp.sheer_boost * 0.35, 0.25, 1.0);
    return vec4<f32>(final_rgb, out_alpha);
}
