// Compact inline neural BRDF MLP decoder for anisotropic hosiery and holographic foil
// multi-scattering. Structured as 8-wide cooperative-vector matrix-vector blocks emulated
// in portable FP32 WGSL so future hardware coop-vec lowering requires zero ABI changes.

struct CoopVecUniforms {
    width: u32,
    height: u32,
    weight_count: u32,
    material_mode: u32,
    denier: f32,
    stretch_area: f32,
    foil_iridescence: f32,
    exposure: f32,
    fresnel_f0: f32,
    aniso_roughness: f32,
    energy_cap: f32,
    frame_index: u32,
    base_tint_r: f32,
    base_tint_g: f32,
    base_tint_b: f32,
    pad0: f32,
};

struct CoopVecQuery {
    wo_x: f32,
    wo_y: f32,
    wo_z: f32,
    denier_override: f32,
    wi_x: f32,
    wi_y: f32,
    wi_z: f32,
    stretch_override: f32,
};

struct CoopVecBrdfOutput {
    brdf_r: f32,
    brdf_g: f32,
    brdf_b: f32,
    energy_norm: f32,
};

// Packed cooperative-vector 8-lane MLP layout (180 floats total):
//   Layer 0 (8 -> 8): 64 weights [0..64]   + 8 biases [64..72]
//   Layer 1 (8 -> 8): 64 weights [72..136] + 8 biases [136..144]
//   Layer 2 (8 -> 4): 32 weights [144..176] + 4 biases [176..180]
const COOP_LANES: u32 = 8u;
const COOP_OUT_DIM: u32 = 4u;
const COOP_L0_W_OFFSET: u32 = 0u;
const COOP_L0_B_OFFSET: u32 = 64u;
const COOP_L1_W_OFFSET: u32 = 72u;
const COOP_L1_B_OFFSET: u32 = 136u;
const COOP_L2_W_OFFSET: u32 = 144u;
const COOP_L2_B_OFFSET: u32 = 176u;
const COOP_TOTAL_WEIGHTS: u32 = 180u;

@group(0) @binding(0)
var<uniform> uniforms: CoopVecUniforms;

@group(0) @binding(1)
var<storage, read> queries: array<CoopVecQuery>;

@group(0) @binding(2)
var<storage, read> weights: array<f32>;

@group(0) @binding(3)
var<storage, read_write> outputs: array<CoopVecBrdfOutput>;

fn leaky_relu_clamped(x: f32) -> f32 {
    let v = select(x * 0.1, x, x > 0.0);
    return clamp(v, -8.0, 8.0);
}

fn sigmoid_unit(x: f32) -> f32 {
    let c = clamp(x, -16.0, 16.0);
    return 1.0 / (1.0 + exp(-c));
}

// Portable FP32 lowering of an 8x8 cooperative-vector matrix-vector multiply + bias.
fn coop_vec_matvec_8x8(
    input_vec: array<f32, 8>,
    weight_offset: u32,
    bias_offset: u32,
) -> array<f32, 8> {
    var out_vec: array<f32, 8>;
    for (var row: u32 = 0u; row < COOP_LANES; row = row + 1u) {
        var acc = weights[bias_offset + row];
        let base = weight_offset + row * COOP_LANES;
        // Split into two vec4 dot products to mirror packed cooperative-vector lanes.
        let w_lo = vec4<f32>(
            weights[base + 0u],
            weights[base + 1u],
            weights[base + 2u],
            weights[base + 3u],
        );
        let w_hi = vec4<f32>(
            weights[base + 4u],
            weights[base + 5u],
            weights[base + 6u],
            weights[base + 7u],
        );
        let x_lo = vec4<f32>(input_vec[0], input_vec[1], input_vec[2], input_vec[3]);
        let x_hi = vec4<f32>(input_vec[4], input_vec[5], input_vec[6], input_vec[7]);
        acc = acc + dot(w_lo, x_lo) + dot(w_hi, x_hi);
        out_vec[row] = leaky_relu_clamped(acc);
    }
    return out_vec;
}

// Portable FP32 lowering of a 4x8 cooperative-vector output projection + bias.
fn coop_vec_matvec_4x8(
    input_vec: array<f32, 8>,
    weight_offset: u32,
    bias_offset: u32,
) -> vec4<f32> {
    var out_vec: array<f32, 4>;
    for (var row: u32 = 0u; row < COOP_OUT_DIM; row = row + 1u) {
        var acc = weights[bias_offset + row];
        let base = weight_offset + row * COOP_LANES;
        let w_lo = vec4<f32>(
            weights[base + 0u],
            weights[base + 1u],
            weights[base + 2u],
            weights[base + 3u],
        );
        let w_hi = vec4<f32>(
            weights[base + 4u],
            weights[base + 5u],
            weights[base + 6u],
            weights[base + 7u],
        );
        let x_lo = vec4<f32>(input_vec[0], input_vec[1], input_vec[2], input_vec[3]);
        let x_hi = vec4<f32>(input_vec[4], input_vec[5], input_vec[6], input_vec[7]);
        acc = acc + dot(w_lo, x_lo) + dot(w_hi, x_hi);
        out_vec[row] = sigmoid_unit(acc);
    }
    return vec4<f32>(out_vec[0], out_vec[1], out_vec[2], out_vec[3]);
}

fn foil_spectral_shift(phase: f32) -> vec3<f32> {
    let shift = vec3<f32>(0.0, 2.0943951, 4.1887902);
    return vec3<f32>(0.5) + vec3<f32>(0.5) * cos(vec3<f32>(phase) + shift);
}

@compute @workgroup_size(8, 8, 1)
fn cs_coop_vec_hosiery(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= uniforms.width || gid.y >= uniforms.height) {
        return;
    }

    let idx = gid.y * uniforms.width + gid.x;
    if (idx >= arrayLength(&queries) || idx >= arrayLength(&outputs)) {
        return;
    }

    let avail_weights = min(uniforms.weight_count, arrayLength(&weights));
    if (avail_weights < COOP_TOTAL_WEIGHTS) {
        var zero_out: CoopVecBrdfOutput;
        zero_out.brdf_r = 0.0;
        zero_out.brdf_g = 0.0;
        zero_out.brdf_b = 0.0;
        zero_out.energy_norm = 0.0;
        outputs[idx] = zero_out;
        return;
    }

    let q = queries[idx];
    let wo = normalize(vec3<f32>(q.wo_x, q.wo_y, q.wo_z));
    let wi = normalize(vec3<f32>(q.wi_x, q.wi_y, q.wi_z));
    let denier = select(uniforms.denier, q.denier_override, q.denier_override > 0.0);
    let stretch = select(uniforms.stretch_area, q.stretch_override, q.stretch_override > 0.0);
    let clamped_denier = clamp(denier / 120.0, 0.0, 1.0);
    let clamped_stretch = clamp(stretch, 0.25, 4.0) * 0.25;

    // 8-lane BRDF feature vector: (wo, wi, normalized stretch_area, normalized denier).
    var x0: array<f32, 8>;
    x0[0] = wo.x;
    x0[1] = wo.y;
    x0[2] = wo.z;
    x0[3] = wi.x;
    x0[4] = wi.y;
    x0[5] = wi.z;
    x0[6] = clamped_stretch;
    x0[7] = clamped_denier;

    let h0 = coop_vec_matvec_8x8(x0, COOP_L0_W_OFFSET, COOP_L0_B_OFFSET);
    let h1 = coop_vec_matvec_8x8(h0, COOP_L1_W_OFFSET, COOP_L1_B_OFFSET);
    let raw_brdf = coop_vec_matvec_4x8(h1, COOP_L2_W_OFFSET, COOP_L2_B_OFFSET);

    let ndotv = clamp(abs(wo.z), 0.04, 1.0);
    let h_vec = normalize(wo + wi);
    let cos_th = clamp(abs(dot(h_vec, vec3<f32>(1.0, 0.0, 0.0))), 0.0, 1.0);
    let sin_th = sqrt(max(1.0 - cos_th * cos_th, 0.0));
    let f0 = clamp(uniforms.fresnel_f0, 0.0, 0.25);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - ndotv, 5.0);

    var tint = vec3<f32>(uniforms.base_tint_r, uniforms.base_tint_g, uniforms.base_tint_b);
    var material_mod = 1.0;
    if (uniforms.material_mode == 1u) {
        // Holographic foil multi-scattering branch with grazing iridescence.
        let irid = foil_spectral_shift((1.0 - ndotv) * 6.2831853 + uniforms.aniso_roughness * 2.0);
        tint = mix(tint, irid, clamp(uniforms.foil_iridescence, 0.0, 1.0));
        material_mod = 0.65 + 0.35 * fresnel;
    } else {
        // Anisotropic hosiery microcylinder sheen and Beer-Lambert denier coupling.
        let sheen = pow(sin_th, 2.0 + 6.0 * clamp(uniforms.aniso_roughness, 0.0, 1.0));
        let optical = max(denier, 1.0) * 0.015 / max(stretch * ndotv, 0.1);
        let density = 1.0 - exp(-optical);
        material_mod = clamp(density * (0.75 + 0.45 * sheen + 0.35 * fresnel), 0.0, 1.0);
    }

    let cap = clamp(uniforms.energy_cap, 0.05, 1.0);
    let exposure = max(uniforms.exposure, 0.0);
    let neural_rgb = raw_brdf.xyz * tint * material_mod * exposure;
    let bounded_rgb = clamp(neural_rgb, vec3<f32>(0.0), vec3<f32>(cap));
    let lum = clamp(dot(bounded_rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0);

    var out: CoopVecBrdfOutput;
    out.brdf_r = bounded_rgb.x;
    out.brdf_g = bounded_rgb.y;
    out.brdf_b = bounded_rgb.z;
    out.energy_norm = clamp(mix(lum, raw_brdf.w * cap, 0.35), 0.0, 1.0);
    outputs[idx] = out;
}
