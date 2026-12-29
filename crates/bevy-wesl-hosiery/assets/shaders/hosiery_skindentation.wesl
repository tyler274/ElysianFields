// Physically-inspired sheer hosiery, fishnet, lace, wet-cloth, and garter-strap
// skindentation shader authored in native Bevy 0.20.1 WESL module syntax.
// Pure ASCII, zero proprietary IP, portable WGSL/SPIR-V/MSL output.

import package::common_math::{
    safe_normalize_or_up,
    schlick_fresnel_scalar,
    spectral_iridescence,
    grid_line_dist,
};

struct HosierySkindentationUniforms {
    view_proj: mat4x4<f32>,
    camera_pos_denier: vec4<f32>,
    light_dir_sigma: vec4<f32>,
    fabric_color_silk: vec4<f32>,
    skin_color_velvet: vec4<f32>,
    irid_tint_strength: vec4<f32>,
    sss_tint_thickness: vec4<f32>,
    pattern_params: vec4<f32>,
    skindent_params: vec4<f32>,
    surface_params: vec4<f32>,
    stretch_and_mode: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: HosierySkindentationUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv_mm: vec2<f32>,
    @location(4) strap_v_and_stretch: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec3<f32>,
    @location(3) uv_mm: vec2<f32>,
    @location(4) strap_v: f32,
    @location(5) area_stretch: f32,
    @location(6) skindent_disp: f32,
};

struct SkindentationResult {
    displacement: f32,
    contact_ao: f32,
    sss_warmth: f32,
    thickness_scale: f32,
};

struct PatternSample {
    coverage: f32,
    bulge_ao: f32,
};

@if(SOLARI_LIVE)
fn solari_gain() -> f32 {
    return constants::SOLARI_BOUNCE_GAIN;
}

@else
fn solari_gain() -> f32 {
    return 1.0;
}

fn eval_skindentation(uv_v: f32) -> SkindentationResult {
    let center_v = uniforms.skindent_params.x;
    let half_w = max(uniforms.skindent_params.y, 0.001);
    let pressure = clamp(uniforms.skindent_params.z, 0.0, 1.0);
    let bulge_ratio = clamp(uniforms.skindent_params.w, 0.0, 2.0);

    let u = (uv_v - center_v) / half_w;
    let abs_u = abs(u);

    var displacement = 0.0;
    var inside_factor = 0.0;
    var bulge_factor = 0.0;

    if (abs_u < 1.0) {
        let c = cos(0.5 * constants::MATH_PI * abs_u);
        inside_factor = c * c;
        displacement = -pressure * inside_factor;
    } else if (abs_u < 2.2) {
        let t = (abs_u - 1.0) / 1.2;
        let s = sin(constants::MATH_PI * t);
        bulge_factor = s * s;
        displacement = pressure * (bulge_ratio / 1.2) * bulge_factor;
    }

    let edge_dist = abs(abs_u - 1.0);
    let edge_band = 1.0 - smoothstep(0.0, 0.35, edge_dist);
    let contact_ao = clamp(1.0 - pressure * (0.42 * edge_band + 0.28 * inside_factor), 0.15, 1.0);
    let sss_warmth = clamp(bulge_factor * pressure - 0.25 * inside_factor * pressure, -0.25, 1.0);
    let thickness_scale = clamp(1.0 - 0.35 * inside_factor * pressure + 0.25 * bulge_factor * pressure, 0.5, 1.5);

    var out: SkindentationResult;
    out.displacement = displacement;
    out.contact_ao = contact_ao;
    out.sss_warmth = sss_warmth;
    out.thickness_scale = thickness_scale;
    return out;
}

@if(SKINDENTATION_DISPLACE)
fn apply_skindentation_offset(position: vec3<f32>, normal: vec3<f32>, disp_norm: f32) -> vec3<f32> {
    let scale = max(uniforms.stretch_and_mode.w, 0.0);
    return position + normal * (disp_norm * scale);
}

@else
fn apply_skindentation_offset(position: vec3<f32>, normal: vec3<f32>, disp_norm: f32) -> vec3<f32> {
    let _unused_n = normal;
    let _unused_d = disp_norm;
    return position;
}

@if(WET_CLOTH)
fn apply_wet_diffuse_scale(wetness: f32) -> f32 {
    let w = clamp(wetness, 0.0, 1.0);
    return mix(1.0, 0.36, 0.85 * w + 0.15 * w * w);
}

@else
fn apply_wet_diffuse_scale(wetness: f32) -> f32 {
    let _unused_w = wetness;
    return 1.0;
}

@if(WET_CLOTH)
fn apply_wet_sheen_boost(wetness: f32) -> f32 {
    return 1.0 + 0.18 * clamp(wetness, 0.0, 1.0);
}

@else
fn apply_wet_sheen_boost(wetness: f32) -> f32 {
    let _unused_w = wetness;
    return 1.0;
}

@if(WET_CLOTH)
fn apply_wet_transmittance_scale(wetness: f32) -> f32 {
    return mix(1.0, 0.72, clamp(wetness, 0.0, 1.0));
}

@else
fn apply_wet_transmittance_scale(wetness: f32) -> f32 {
    let _unused_w = wetness;
    return 1.0;
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    let n = safe_normalize_or_up(in.normal);
    let t = safe_normalize_or_up(in.tangent);
    let sk = eval_skindentation(in.strap_v_and_stretch.x);
    let displaced = apply_skindentation_offset(in.position, n, sk.displacement);

    var out: VertexOutput;
    out.clip_position = uniforms.view_proj * vec4<f32>(displaced, 1.0);
    out.world_pos = displaced;
    out.world_normal = n;
    out.world_tangent = t;
    out.uv_mm = in.uv_mm;
    out.strap_v = in.strap_v_and_stretch.x;
    out.area_stretch = max(in.strap_v_and_stretch.y, 0.05);
    out.skindent_disp = sk.displacement;
    return out;
}

fn eval_diamond_fishnet(uv_mm: vec2<f32>, pitch: f32, radius: f32) -> PatternSample {
    let p = (uv_mm.x + uv_mm.y) * constants::INV_SQRT2;
    let q = (uv_mm.x - uv_mm.y) * constants::INV_SQRT2;
    let dp = grid_line_dist(p, pitch);
    let dq = grid_line_dist(q, pitch);
    let sdf = min(dp, dq) - radius;

    let fw = max(max(fwidth(p), fwidth(q)), 0.0002);
    let raw_cov = 1.0 - smoothstep(-0.5 * fw, 0.5 * fw, sdf);
    let cord_frac = clamp((2.0 * radius) / pitch, 0.0, 1.0);
    let mean_cov = clamp(2.0 * cord_frac - cord_frac * cord_frac, 0.0, 1.0);
    let mip_fade = smoothstep(0.35 * pitch, 1.25 * pitch, fw);
    let coverage = clamp(mix(raw_cov, mean_cov, mip_fade), 0.0, 1.0);

    var out: PatternSample;
    out.coverage = coverage;
    out.bulge_ao = clamp(1.0 - 0.30 * coverage, 0.0, 1.0);
    return out;
}

fn eval_hex_fishnet(uv_mm: vec2<f32>, pitch: f32, radius: f32) -> PatternSample {
    let a0 = uv_mm.x;
    let a1 = 0.5 * uv_mm.x + constants::HALF_SQRT3 * uv_mm.y;
    let a2 = -0.5 * uv_mm.x + constants::HALF_SQRT3 * uv_mm.y;
    let d0 = grid_line_dist(a0, pitch);
    let d1 = grid_line_dist(a1, pitch);
    let d2 = grid_line_dist(a2, pitch);
    let sdf = min(d0, min(d1, d2)) - radius;

    let fw = max(max(fwidth(a0), max(fwidth(a1), fwidth(a2))), 0.0002);
    let raw_cov = 1.0 - smoothstep(-0.5 * fw, 0.5 * fw, sdf);
    let cord_frac = clamp((2.0 * radius) / pitch, 0.0, 1.0);
    let mean_cov = clamp(3.0 * cord_frac - 3.0 * cord_frac * cord_frac + cord_frac * cord_frac * cord_frac, 0.0, 1.0);
    let mip_fade = smoothstep(0.32 * pitch, 1.15 * pitch, fw);
    let coverage = clamp(mix(raw_cov, mean_cov, mip_fade), 0.0, 1.0);

    var out: PatternSample;
    out.coverage = coverage;
    out.bulge_ao = clamp(1.0 - 0.34 * coverage, 0.0, 1.0);
    return out;
}

fn eval_scalloped_lace(uv_mm: vec2<f32>, pitch: f32, radius: f32, freq: f32) -> PatternSample {
    let arch = abs(sin(uv_mm.x * max(freq, 0.01))) * pitch * 0.45;
    let band_dist = abs(fract(uv_mm.y / pitch) * pitch - 0.5 * pitch) - (radius * 1.4 + arch * 0.35);
    let eyelet_p = (uv_mm.x + uv_mm.y) * constants::INV_SQRT2;
    let eyelet_q = (uv_mm.x - uv_mm.y) * constants::INV_SQRT2;
    let eyelet = min(grid_line_dist(eyelet_p, pitch * 0.5), grid_line_dist(eyelet_q, pitch * 0.5)) - radius * 0.6;
    let sdf = min(band_dist, eyelet);

    let fw = max(max(fwidth(uv_mm.x), fwidth(uv_mm.y)), 0.0002);
    let raw_cov = 1.0 - smoothstep(-0.5 * fw, 0.5 * fw, sdf);
    let mip_fade = smoothstep(0.35 * pitch, 1.2 * pitch, fw);
    let coverage = clamp(mix(raw_cov, 0.58, mip_fade), 0.0, 1.0);

    var out: PatternSample;
    out.coverage = coverage;
    out.bulge_ao = clamp(1.0 - 0.28 * coverage, 0.0, 1.0);
    return out;
}

fn eval_compression_bunching(area_stretch: f32, uv_v: f32) -> vec2<f32> {
    let comp = clamp(1.0 - area_stretch, 0.0, 0.65);
    let ripple = sin(uv_v * 3.8);
    let wrinkle_slope = comp * ripple * 0.28;
    let opacity_boost = 1.0 + comp * 0.65;
    return vec2<f32>(wrinkle_slope, opacity_boost);
}

fn eval_dual_lobe_sheen(
    cos_theta_v: f32,
    t_dot_h: f32,
    n_dot_h: f32,
    silk_strength: f32,
    velvet_strength: f32,
    anisotropy: f32,
) -> f32 {
    let sin_th = sqrt(max(1.0 - t_dot_h * t_dot_h, 0.0));
    let sin_tv = sqrt(max(1.0 - cos_theta_v * cos_theta_v, 0.0));
    let silk_exp = 2.0 + 4.0 * clamp(anisotropy, 0.0, 1.0);
    let silk_lobe = silk_strength * pow(sin_th, silk_exp) * (0.35 + 0.65 * sin_tv);

    let grazing = clamp(1.0 - cos_theta_v, 0.0, 1.0);
    let vel_spread = (n_dot_h - 0.15) / 0.45;
    let velvet_lobe = velvet_strength * pow(grazing, 2.2) * (0.45 + 0.55 * exp(-vel_spread * vel_spread));
    return silk_lobe + velvet_lobe;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = safe_normalize_or_up(in.world_tangent);
    let bunch = eval_compression_bunching(in.area_stretch, in.uv_mm.y);
    let b_ref = safe_normalize_or_up(cross(in.world_normal, t));
    let n = safe_normalize_or_up(in.world_normal + t * (bunch.x * 0.25) + b_ref * bunch.x);
    let v_dir = safe_normalize_or_up(uniforms.camera_pos_denier.xyz - in.world_pos);
    let l_dir = safe_normalize_or_up(uniforms.light_dir_sigma.xyz);
    let h_dir = safe_normalize_or_up(l_dir + v_dir);

    let cos_theta_v = clamp(abs(dot(n, v_dir)), 0.05, 1.0);
    let n_dot_l = max(dot(n, l_dir), 0.0);
    let n_dot_h = max(dot(n, h_dir), 0.0);
    let t_dot_h = clamp(dot(t, h_dir), -1.0, 1.0);

    let stretch_uv = max(uniforms.stretch_and_mode.xy, vec2<f32>(0.2, 0.2));
    let stretched_uv = vec2<f32>(in.uv_mm.x / stretch_uv.x, in.uv_mm.y / stretch_uv.y);

    let pitch = max(uniforms.pattern_params.x, 0.1);
    let radius = clamp(uniforms.pattern_params.y, 0.0, 0.48 * pitch);
    let mode_id = u32(round(clamp(uniforms.stretch_and_mode.z, 0.0, 3.0)));

    var pat: PatternSample;
    pat.coverage = 1.0;
    pat.bulge_ao = 1.0;
    if (mode_id == 1u) {
        pat = eval_diamond_fishnet(stretched_uv, pitch, radius);
    } else if (mode_id == 2u) {
        pat = eval_hex_fishnet(stretched_uv, pitch, radius);
    } else if (mode_id == 3u) {
        pat = eval_scalloped_lace(stretched_uv, pitch, radius, uniforms.pattern_params.z);
    }

    // Tech-seam decal mask modulated by UV strain.
    let seam_width = max(uniforms.pattern_params.w, 0.05) * (0.65 + 0.35 * stretch_uv.x);
    let seam_dist = abs(fract(stretched_uv.x / (pitch * 8.0)) * pitch * 8.0 - pitch * 4.0);
    let seam_mask = 1.0 - smoothstep(0.0, seam_width, seam_dist);

    // Dynamic snag / ladder-run mask that opens under lateral strain.
    let snag_strength = clamp(uniforms.surface_params.y, 0.0, 1.0);
    let snag_u = uniforms.surface_params.z;
    let ladder_half_w = 0.04 + 0.38 * snag_strength * stretch_uv.x;
    let snag_dist = abs(fract(stretched_uv.x * 0.05 - snag_u) - 0.5);
    let run_open = 1.0 - smoothstep(0.0, ladder_half_w, snag_dist);
    let snag_cut = snag_strength * run_open;
    let snag_edge = snag_strength * (1.0 - smoothstep(0.0, 0.06, abs(snag_dist - ladder_half_w)));

    let effective_cov = clamp((pat.coverage * (1.0 - 0.85 * snag_cut)) + 0.25 * seam_mask, 0.0, 1.0);

    // Strain-coupled Beer-Lambert transmittance (5D..80D).
    let denier = clamp(uniforms.camera_pos_denier.w, 5.0, 80.0);
    let sigma = max(uniforms.light_dir_sigma.w, 0.0);
    let rest_thickness = max(uniforms.sss_tint_thickness.w, 0.0);
    let denier_factor = denier / 20.0;
    let optical_path = (rest_thickness * denier_factor * bunch.y) / (in.area_stretch * cos_theta_v);
    let wetness = clamp(uniforms.surface_params.x, 0.0, 1.0);
    let base_trans = clamp(exp(-sigma * optical_path), 0.0, 1.0);
    let wet_trans = clamp(pow(max(base_trans, 0.0001), 1.0 / max(apply_wet_transmittance_scale(wetness), 0.1)), 0.0, 1.0);
    let opacity = clamp((1.0 - wet_trans) * effective_cov, 0.0, 1.0);

    // Skindentation AO and blood-compression SSS modulation.
    let sk = eval_skindentation(in.strap_v);
    let total_ao = clamp(sk.contact_ao * pat.bulge_ao, 0.1, 1.0);
    let base_skin = uniforms.skin_color_velvet.rgb;
    let sss_tint = uniforms.sss_tint_thickness.rgb;
    let sss_mix = clamp(sk.sss_warmth * 0.65, 0.0, 0.85);
    let blanched_mix = clamp(-sk.sss_warmth * 0.6, 0.0, 0.35);
    let skin_sss = mix(mix(base_skin, sss_tint, sss_mix), base_skin * 1.12, blanched_mix);
    let skin_thickness_light = (0.30 + 0.70 * n_dot_l) * (0.85 + 0.15 * sk.thickness_scale);
    let lit_skin = skin_sss * skin_thickness_light * total_ao * solari_gain();

    // Dual-lobe sheen + view-angle iridescence + wetness response.
    let base_sheen = eval_dual_lobe_sheen(
        cos_theta_v,
        t_dot_h,
        n_dot_h,
        uniforms.fabric_color_silk.w,
        uniforms.skin_color_velvet.w,
        uniforms.surface_params.w,
    );
    let fresnel = schlick_fresnel_scalar(cos_theta_v, 0.04);
    let irid_phase = (1.0 - cos_theta_v) * 1.35 + dot(t, v_dir) * 0.25;
    let irid_rgb = mix(vec3<f32>(1.0), spectral_iridescence(irid_phase) * uniforms.irid_tint_strength.rgb, uniforms.irid_tint_strength.w);

    let wet_diffuse = apply_wet_diffuse_scale(wetness);
    let wet_sheen = apply_wet_sheen_boost(wetness);
    let fabric_diffuse = uniforms.fabric_color_silk.rgb * wet_diffuse * (0.24 + 0.76 * n_dot_l) * (1.0 - 0.18 * seam_mask);
    let sheen_rgb = irid_rgb * (base_sheen * wet_sheen + fresnel * 0.06 + snag_edge * 0.18) * solari_gain();
    let lit_fabric = (fabric_diffuse + sheen_rgb) * total_ao;

    let final_rgb = mix(lit_skin, lit_fabric, opacity);
    return vec4<f32>(final_rgb, 1.0);
}
