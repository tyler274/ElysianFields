// Clean-room DLSS 5 3D-guided neural path tracing radiance inference shader.
// Portable WGSL (zero hardware extensions, zero NaN/Inf, energy-conserving).

struct Dlss5NeuralRadianceUniforms {
    width: u32,
    height: u32,
    frame_index: u32,
    style_lock_bps: u32,
    max_radiance_clamp: f32,
    multi_bounce_gain: f32,
    semantic_guide_weight: f32,
    dvsm_fast_weight_scale: f32,
    history_blend_alpha: f32,
    energy_conservation_cap: f32,
    num_fast_weight_tiles: u32,
    reset_history: u32,
    class_boost_pad: vec4<f32>,
};

struct Dlss5GbufferSample {
    normal_depth: vec4<f32>,
    roughness_class: vec4<f32>,
    diffuse_albedo: vec4<f32>,
    specular_albedo: vec4<f32>,
    primary_radiance: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: Dlss5NeuralRadianceUniforms;
@group(0) @binding(1) var<storage, read> gbuffer_guide: array<Dlss5GbufferSample>;
@group(0) @binding(2) var<storage, read> dvsm_fast_weights: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read_write> radiance_out: array<vec4<f32>>;

fn is_finite_f32(x: f32) -> bool {
    return (x == x) && (abs(x) < 3.402823e38);
}

fn safe_finite_nonneg(x: f32, upper: f32) -> f32 {
    if (!is_finite_f32(x)) {
        return 0.0;
    }
    return clamp(x, 0.0, upper);
}

fn safe_finite_signed(x: f32, bound: f32) -> f32 {
    if (!is_finite_f32(x)) {
        return 0.0;
    }
    return clamp(x, -bound, bound);
}

fn safe_finite_rgb(c: vec3<f32>, upper: f32) -> vec3<f32> {
    return vec3<f32>(
        safe_finite_nonneg(c.x, upper),
        safe_finite_nonneg(c.y, upper),
        safe_finite_nonneg(c.z, upper),
    );
}

// Semantic material class IDs:
// 0 = default, 1 = skin, 2 = hosiery, 3 = velvet,
// 4 = satin, 5 = clear_vinyl, 6 = gemstone, 7 = foil.
fn semantic_multi_bounce_tint(class_id: u32, roughness: f32) -> vec3<f32> {
    let r = clamp(roughness, 0.02, 1.0);
    if (class_id == 1u) {
        return vec3<f32>(1.08, 0.98, 0.94);
    }
    if (class_id == 2u) {
        return vec3<f32>(0.96, 0.96, 1.02) * (1.0 + (1.0 - r) * 0.12);
    }
    if (class_id == 3u) {
        return vec3<f32>(1.02, 0.99, 1.04) * (0.9 + r * 0.18);
    }
    if (class_id == 4u) {
        return vec3<f32>(1.04, 1.03, 1.06);
    }
    if (class_id == 5u) {
        return vec3<f32>(1.05, 1.06, 1.08);
    }
    if (class_id == 6u) {
        return vec3<f32>(1.10, 1.05, 1.12);
    }
    if (class_id == 7u) {
        return vec3<f32>(1.12, 1.10, 1.08);
    }
    return vec3<f32>(1.0, 1.0, 1.0);
}

fn eval_dvsm_tile_modulation(tile_idx: u32, normal: vec3<f32>, roughness: f32) -> vec3<f32> {
    let buf_len = arrayLength(&dvsm_fast_weights);
    if (buf_len == 0u) {
        return vec3<f32>(1.0, 1.0, 1.0);
    }
    let count = min(max(params.num_fast_weight_tiles, 1u), buf_len);
    let idx = tile_idx % count;
    let coeff = dvsm_fast_weights[idx];
    let safe_w = vec4<f32>(
        safe_finite_signed(coeff.x, 2.0),
        safe_finite_signed(coeff.y, 2.0),
        safe_finite_signed(coeff.z, 2.0),
        safe_finite_signed(coeff.w, 2.0),
    );
    let directional = dot(normal, normalize(vec3<f32>(0.35, 0.82, 0.45))) * 0.5 + 0.5;
    let scale = safe_finite_nonneg(params.dvsm_fast_weight_scale, 2.0);
    let mod_base = 1.0 + scale * (0.25 * safe_w.w * (1.0 - roughness) + 0.15 * directional);
    return max(vec3<f32>(0.0), vec3<f32>(mod_base) + scale * 0.12 * safe_w.xyz);
}

@compute @workgroup_size(8, 8, 1)
fn cs_dlss5_neural_radiance(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (params.width == 0u || params.height == 0u) {
        return;
    }
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let idx = gid.y * params.width + gid.x;
    if (idx >= arrayLength(&gbuffer_guide) || idx >= arrayLength(&radiance_out)) {
        return;
    }
    let sample = gbuffer_guide[idx];

    let max_rad = max(safe_finite_nonneg(params.max_radiance_clamp, 64.0), 0.001);
    let energy_cap = clamp(safe_finite_nonneg(params.energy_conservation_cap, 1.0), 0.0, 1.0);
    let style_lock_alpha = clamp(f32(params.style_lock_bps) / 10000.0, 0.0, 1.0);
    let guide_w = clamp(safe_finite_nonneg(params.semantic_guide_weight, 1.0), 0.0, 1.0);
    let bounce_gain = clamp(safe_finite_nonneg(params.multi_bounce_gain, 4.0), 0.0, 4.0);

    let n_raw = sample.normal_depth.xyz;
    let n_safe = vec3<f32>(
        safe_finite_signed(n_raw.x, 1e6),
        safe_finite_signed(n_raw.y, 1e6),
        safe_finite_signed(n_raw.z, 1e6),
    );
    let n_len_sq = dot(n_safe, n_safe);
    let n = select(vec3<f32>(0.0, 1.0, 0.0), n_safe / sqrt(max(n_len_sq, 1e-6)), n_len_sq > 1e-6);
    let roughness = clamp(safe_finite_nonneg(sample.roughness_class.x, 1.0), 0.02, 1.0);
    let class_clamped = safe_finite_nonneg(sample.roughness_class.y, 7.0);
    let class_id = min(u32(class_clamped), 7u);

    let diff = safe_finite_rgb(sample.diffuse_albedo.rgb, energy_cap);
    let spec = safe_finite_rgb(sample.specular_albedo.rgb, energy_cap);
    let energy_budget = min(diff + spec, vec3<f32>(energy_cap));

    let primary = safe_finite_rgb(sample.primary_radiance.rgb, max_rad);
    let tile_idx = (gid.y / 8u) * max((params.width + 7u) / 8u, 1u) + (gid.x / 8u);
    let dvsm_mod = eval_dvsm_tile_modulation(tile_idx, n, roughness);
    let semantic_tint = mix(vec3<f32>(1.0), semantic_multi_bounce_tint(class_id, roughness), guide_w);

    // Strictly cap indirect contribution against energy_budget to prevent runaway amplification.
    let raw_indirect = energy_budget * semantic_tint * dvsm_mod * (bounce_gain * 0.25);
    let indirect_est = min(safe_finite_rgb(raw_indirect, energy_cap), energy_budget);
    let neural_total = safe_finite_rgb(primary + indirect_est, max_rad);

    // Blend back toward artist-authored primary Solari radiance using style lock.
    let blended = mix(neural_total, primary, style_lock_alpha);
    let final_rgb = safe_finite_rgb(blended, max_rad);
    radiance_out[idx] = vec4<f32>(final_rgb, 1.0);
}
