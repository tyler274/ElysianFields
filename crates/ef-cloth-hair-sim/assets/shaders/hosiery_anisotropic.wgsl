// Physically-inspired anisotropic hosiery and fishnet shader.
// Implements strain-coupled Beer-Lambert grazing transmittance,
// anisotropic microcylinder sheen, fwidth-filtered diamond fishnet SDF,
// and knot skin-bulge normal offset.

struct HosieryUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec3<f32>,
    extinction_sigma: f32,
    light_dir: vec3<f32>,
    rest_thickness: f32,
    fabric_color: vec3<f32>,
    sheen_strength: f32,
    skin_color: vec3<f32>,
    anisotropy: f32,
    lattice_pitch_mm: f32,
    cord_radius_mm: f32,
    knot_bulge_strength: f32,
    pattern_mode: u32,
    stretch_uv: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: HosieryUniforms;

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

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = uniforms.view_proj * vec4<f32>(in.position, 1.0);
    out.world_pos = in.position;
    out.world_normal = normalize(in.normal);
    out.world_tangent = normalize(in.tangent);
    out.uv_mm = in.uv_mm;
    out.area_stretch = max(in.area_stretch, 0.0001);
    return out;
}

fn grid_line_dist(coord: f32, period: f32) -> f32 {
    let cell = fract(coord / period);
    return min(cell, 1.0 - cell) * period;
}

struct FishnetEval {
    coverage: f32,
    bulge_offset: f32,
    ao: f32,
};

fn evaluate_diamond_fishnet(uv_mm: vec2<f32>) -> FishnetEval {
    let pitch = max(uniforms.lattice_pitch_mm, 0.05);
    let radius = clamp(uniforms.cord_radius_mm, 0.0, 0.49 * pitch);
    let stretch = max(uniforms.stretch_uv, vec2<f32>(0.1, 0.1));
    let u = uv_mm.x / stretch.x;
    let v = uv_mm.y / stretch.y;

    let inv_sqrt2 = 0.70710678;
    let p = (u + v) * inv_sqrt2;
    let q = (u - v) * inv_sqrt2;

    let dp = grid_line_dist(p, pitch);
    let dq = grid_line_dist(q, pitch);
    let dist_to_cord = min(dp, dq) - radius;

    let fw = max(max(fwidth(p), fwidth(q)), 0.0002);
    let half_aa = 0.5 * fw;
    let raw_cov = 1.0 - smoothstep(-half_aa, half_aa, dist_to_cord);

    let cord_frac = clamp((2.0 * radius) / pitch, 0.0, 1.0);
    let mean_cov = clamp(2.0 * cord_frac - cord_frac * cord_frac, 0.0, 1.0);
    let aa_blend = smoothstep(0.35 * pitch, 1.25 * pitch, fw);
    let coverage = clamp(mix(raw_cov, mean_cov, aa_blend), 0.0, 1.0);

    let knot_dist = sqrt(dp * dp + dq * dq);
    let knot_radius = max(radius * 2.6, 0.25);
    let bulge_profile = 1.0 - smoothstep(0.0, knot_radius, knot_dist);
    let bulge_offset = clamp(uniforms.knot_bulge_strength * bulge_profile * (1.0 - aa_blend), 0.0, 1.0);
    let ao = clamp(1.0 - 0.35 * coverage - 0.15 * bulge_offset, 0.0, 1.0);

    var result: FishnetEval;
    result.coverage = coverage;
    result.bulge_offset = bulge_offset;
    result.ao = ao;
    return result;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let base_n = normalize(in.world_normal);
    let t = normalize(in.world_tangent);
    let b = normalize(cross(base_n, t));
    let v_dir = normalize(uniforms.camera_pos - in.world_pos);
    let l_dir = normalize(uniforms.light_dir);

    var coverage = 1.0;
    var bulge = 0.0;
    var ao = 1.0;
    if (uniforms.pattern_mode != 0u) {
        let net = evaluate_diamond_fishnet(in.uv_mm);
        coverage = net.coverage;
        bulge = net.bulge_offset;
        ao = net.ao;
    }

    // Apply subtle skin-bulge normal offset radiating around fishnet knots.
    let n_offset = normalize(base_n + t * (bulge * 0.22) + b * (bulge * 0.22));
    let cos_theta_v = clamp(abs(dot(n_offset, v_dir)), 0.05, 1.0);
    let stretch = max(in.area_stretch, 0.0001);

    // Strain-coupled Beer-Lambert grazing transmittance.
    let optical_path = max(uniforms.rest_thickness, 0.0) / (stretch * cos_theta_v);
    let transmittance = clamp(exp(-max(uniforms.extinction_sigma, 0.0) * optical_path), 0.0, 1.0);
    let knit_opacity = clamp(1.0 - transmittance, 0.0, 1.0);
    let effective_opacity = clamp(knit_opacity * coverage, 0.0, 1.0);

    // Anisotropic microcylinder grazing sheen.
    let h_dir = normalize(l_dir + v_dir);
    let sin_th = sqrt(max(1.0 - pow(dot(t, h_dir), 2.0), 0.0));
    let sin_theta_v = sqrt(max(1.0 - cos_theta_v * cos_theta_v, 0.0));
    let sheen_exp = 1.0 + 3.0 * clamp(uniforms.anisotropy, 0.0, 1.0);
    let sheen = uniforms.sheen_strength * pow(sin_th, sheen_exp) * (0.35 + 0.65 * sin_theta_v);

    let ndotl = max(dot(n_offset, l_dir), 0.0);
    let lit_skin = uniforms.skin_color * (0.28 + 0.72 * ndotl) * ao;
    let lit_fabric = uniforms.fabric_color * (0.22 + 0.78 * ndotl) + vec3<f32>(sheen);
    let final_rgb = mix(lit_skin, lit_fabric, effective_opacity);

    return vec4<f32>(final_rgb, 1.0);
}
