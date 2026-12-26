// Physically-based anisotropic hosiery and band-limited diamond fishnet shader.
// HosieryUniformBlock matches the host #[repr(C)] 48-byte layout byte-for-byte
// using scalar f32/u32 fields so every member offset matches exactly (0..48).

struct HosieryUniformBlock {
    denier: f32,                 // byte offset 0
    anisotropic_ratio: f32,      // byte offset 4
    moire_filter_strength: f32,  // byte offset 8
    mip_bias_ev: f32,            // byte offset 12
    fresnel_f0: f32,             // byte offset 16
    weave_mode_u32: u32,         // byte offset 20
    transmission_r: f32,         // byte offset 24
    transmission_g: f32,         // byte offset 28
    transmission_b: f32,         // byte offset 32
    pad: u32,                    // byte offset 36
    pad_align_0: u32,            // byte offset 40
    pad_align_1: u32,            // byte offset 44
};

struct HosieryFrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec3<f32>,
    lattice_pitch_mm: f32,
    light_dir: vec3<f32>,
    cord_radius_mm: f32,
    fabric_color: vec3<f32>,
    knot_bulge_strength: f32,
    stretch_uv: vec2<f32>,
    pad0: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> material: HosieryUniformBlock;

@group(0) @binding(1)
var<uniform> frame: HosieryFrameUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec3<f32>,
    @location(3) uv_mm: vec2<f32>,
    @location(4) area_stretch: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec3<f32>,
    @location(3) uv_mm: vec2<f32>,
    @location(4) area_stretch: f32,
};

struct WeaveSample {
    coverage: f32,
    bulge: f32,
    ao: f32,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = frame.view_proj * vec4<f32>(in.position, 1.0);
    out.world_pos = in.position;
    out.world_normal = normalize(in.normal);
    out.world_tangent = normalize(in.tangent);
    out.uv_mm = in.uv_mm;
    out.area_stretch = max(in.area_stretch, 0.05);
    return out;
}

fn lattice_dist(coord: f32, period: f32) -> f32 {
    let cell = fract(coord / period);
    return min(cell, 1.0 - cell) * period;
}

fn evaluate_bandlimited_weave(uv_mm: vec2<f32>, mode: u32) -> WeaveSample {
    var res: WeaveSample;
    res.coverage = 1.0;
    res.bulge = 0.0;
    res.ao = 1.0;

    if (mode == 0u || mode == 1u) {
        return res;
    }

    let pitch = max(frame.lattice_pitch_mm, 0.05);
    let radius = clamp(frame.cord_radius_mm, 0.01, 0.48 * pitch);
    let stretch = max(frame.stretch_uv, vec2<f32>(0.1, 0.1));
    let u = uv_mm.x / stretch.x;
    let v = uv_mm.y / stretch.y;

    let inv_sqrt2 = 0.70710678;
    let p = (u + v) * inv_sqrt2;
    let q = (u - v) * inv_sqrt2;

    let dp = lattice_dist(p, pitch);
    let dq = lattice_dist(q, pitch);
    let dist_cord = min(dp, dq) - radius;

    // Band-limit using screen derivatives inflated by anti-moire mip bias EV.
    let bias_scale = exp2(clamp(material.mip_bias_ev, 0.0, 4.0) * 0.5);
    let base_fw = max(max(fwidth(p), fwidth(q)), 0.00025) * bias_scale;
    let half_aa = 0.5 * base_fw;
    var raw_cov = 1.0 - smoothstep(-half_aa, half_aa, dist_cord);

    if (mode == 3u) {
        // Lace trim modulates the diamond lattice with a secondary floral scallop wave.
        let scallop = 0.55 + 0.45 * cos(p * 3.1415926 / pitch) * cos(q * 3.1415926 / pitch);
        raw_cov = clamp(raw_cov * 0.8 + scallop * 0.35, 0.0, 1.0);
    }

    let cord_frac = clamp((2.0 * radius) / pitch, 0.0, 1.0);
    let mean_cov = clamp(2.0 * cord_frac - cord_frac * cord_frac, 0.0, 1.0);
    let nyquist_blend = smoothstep(0.28 * pitch, 1.15 * pitch, base_fw);
    let filter_strength = clamp(material.moire_filter_strength, 0.0, 1.0);
    let effective_blend = clamp(max(nyquist_blend, filter_strength * nyquist_blend), 0.0, 1.0);

    let knot_dist = sqrt(dp * dp + dq * dq);
    let knot_radius = max(radius * 2.5, 0.2);
    let bulge_profile = 1.0 - smoothstep(0.0, knot_radius, knot_dist);

    res.coverage = clamp(mix(raw_cov, mean_cov, effective_blend), 0.0, 1.0);
    res.bulge = clamp(frame.knot_bulge_strength * bulge_profile * (1.0 - effective_blend), 0.0, 1.0);
    res.ao = clamp(1.0 - 0.32 * res.coverage - 0.14 * res.bulge, 0.0, 1.0);
    return res;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let base_n = normalize(in.world_normal);
    let t = normalize(in.world_tangent);
    let b = normalize(cross(base_n, t));
    let v_dir = normalize(frame.camera_pos - in.world_pos);
    let l_dir = normalize(frame.light_dir);

    let weave = evaluate_bandlimited_weave(in.uv_mm, material.weave_mode_u32);
    let n_offset = normalize(base_n + t * (weave.bulge * 0.2) + b * (weave.bulge * 0.2));
    let ndotv = clamp(abs(dot(n_offset, v_dir)), 0.04, 1.0);
    let ndotl = max(dot(n_offset, l_dir), 0.0);

    // Denier-coupled Beer-Lambert grazing transmittance.
    let denier_sigma = max(material.denier, 1.0) * 0.018;
    let base_opacity_scale = select(1.0, 1.85, material.weave_mode_u32 == 1u);
    let optical_path = (base_opacity_scale) / (max(in.area_stretch, 0.05) * ndotv);
    let transmittance = clamp(exp(-denier_sigma * optical_path), 0.0, 1.0);
    let fiber_opacity = clamp((1.0 - transmittance) * weave.coverage, 0.0, 1.0);

    // Energy-conserving Schlick Fresnel + anisotropic microcylinder sheen.
    let f0 = clamp(material.fresnel_f0, 0.0, 0.16);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - ndotv, 5.0);
    let h_dir = normalize(l_dir + v_dir);
    let t_dot_h = clamp(dot(t, h_dir), -1.0, 1.0);
    let sin_th = sqrt(max(1.0 - t_dot_h * t_dot_h, 0.0));
    let aniso_exp = 1.5 + 6.0 * clamp(material.anisotropic_ratio, 0.0, 1.0);
    let sheen = pow(sin_th, aniso_exp) * (fresnel * 1.65) * weave.coverage;

    let skin_rgb = vec3<f32>(material.transmission_r, material.transmission_g, material.transmission_b);
    let lit_skin = skin_rgb * (0.28 + 0.72 * ndotl) * weave.ao;
    let lit_fabric = frame.fabric_color * (0.22 + 0.78 * ndotl) + vec3<f32>(sheen);
    let energy_budget = clamp(fiber_opacity + fresnel * weave.coverage * 0.15, 0.0, 1.0);
    let final_rgb = mix(lit_skin, lit_fabric, energy_budget);

    return vec4<f32>(final_rgb, 1.0);
}
