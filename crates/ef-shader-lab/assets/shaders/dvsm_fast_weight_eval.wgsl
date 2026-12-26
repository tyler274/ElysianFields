// TTB-DVSM O(1) baked fast-weight MLP novel-view evaluation compute shader.
// Evaluates view-dependent radiance and opacity from a compact read-only fast-weight
// buffer with zero KV-cache allocation and zero temporal history buffers.

struct DvsmUniforms {
    width: u32,
    height: u32,
    weight_count: u32,
    frame_index: u32,
    camera_origin_x: f32,
    camera_origin_y: f32,
    camera_origin_z: f32,
    fov_scale: f32,
    camera_right_x: f32,
    camera_right_y: f32,
    camera_right_z: f32,
    exposure: f32,
    camera_up_x: f32,
    camera_up_y: f32,
    camera_up_z: f32,
    max_radiance: f32,
    camera_fwd_x: f32,
    camera_fwd_y: f32,
    camera_fwd_z: f32,
    pad0: f32,
};

struct DvsmRadianceSample {
    radiance_r: f32,
    radiance_g: f32,
    radiance_b: f32,
    opacity: f32,
};

// Packed fast-weight MLP layout (548 floats total, zero KV-cache state):
//   Layer 0 (12 -> 16): 192 weights [0..192]  + 16 biases [192..208]
//   Layer 1 (16 -> 16): 256 weights [208..464] + 16 biases [464..480]
//   Layer 2 (16 ->  4):  64 weights [480..544] +  4 biases [544..548]
const DVSM_INPUT_DIM: u32 = 12u;
const DVSM_HIDDEN_DIM: u32 = 16u;
const DVSM_OUTPUT_DIM: u32 = 4u;
const DVSM_L0_W_OFFSET: u32 = 0u;
const DVSM_L0_B_OFFSET: u32 = 192u;
const DVSM_L1_W_OFFSET: u32 = 208u;
const DVSM_L1_B_OFFSET: u32 = 464u;
const DVSM_L2_W_OFFSET: u32 = 480u;
const DVSM_L2_B_OFFSET: u32 = 544u;
const DVSM_TOTAL_WEIGHTS: u32 = 548u;
const PI: f32 = 3.14159265;

@group(0) @binding(0)
var<uniform> uniforms: DvsmUniforms;

@group(0) @binding(1)
var<storage, read> fast_weights: array<f32>;

@group(0) @binding(2)
var<storage, read_write> outputs: array<DvsmRadianceSample>;

fn silu_activation(x: f32) -> f32 {
    let clamped = clamp(x, -16.0, 16.0);
    return clamped / (1.0 + exp(-clamped));
}

fn sigmoid_bounded(x: f32) -> f32 {
    let clamped = clamp(x, -16.0, 16.0);
    return 1.0 / (1.0 + exp(-clamped));
}

fn softplus_bounded(x: f32) -> f32 {
    let clamped = clamp(x, -16.0, 16.0);
    return log(1.0 + exp(clamped));
}

fn encode_dvsm_ray(origin: vec3<f32>, dir: vec3<f32>) -> array<f32, 12> {
    let d = normalize(dir);
    let o = clamp(origin, vec3<f32>(-8.0), vec3<f32>(8.0)) * 0.125;
    let phase = d * PI;
    var feats: array<f32, 12>;
    feats[0] = o.x;
    feats[1] = o.y;
    feats[2] = o.z;
    feats[3] = d.x;
    feats[4] = d.y;
    feats[5] = d.z;
    feats[6] = sin(phase.x);
    feats[7] = cos(phase.x);
    feats[8] = sin(phase.y);
    feats[9] = cos(phase.y);
    feats[10] = sin(phase.z);
    feats[11] = cos(phase.z);
    return feats;
}

@compute @workgroup_size(8, 8, 1)
fn cs_dvsm_eval(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= uniforms.width || gid.y >= uniforms.height) {
        return;
    }

    let pixel_idx = gid.y * uniforms.width + gid.x;
    if (pixel_idx >= arrayLength(&outputs)) {
        return;
    }

    let avail_weights = min(uniforms.weight_count, arrayLength(&fast_weights));
    if (avail_weights < DVSM_TOTAL_WEIGHTS) {
        var empty_out: DvsmRadianceSample;
        empty_out.radiance_r = 0.0;
        empty_out.radiance_g = 0.0;
        empty_out.radiance_b = 0.0;
        empty_out.opacity = 0.0;
        outputs[pixel_idx] = empty_out;
        return;
    }

    let dims = vec2<f32>(f32(max(uniforms.width, 1u)), f32(max(uniforms.height, 1u)));
    let uv = (vec2<f32>(f32(gid.x), f32(gid.y)) + vec2<f32>(0.5)) / dims;
    let aspect = dims.x / dims.y;
    let ndc = uv * 2.0 - vec2<f32>(1.0);
    let fov = max(uniforms.fov_scale, 0.05);

    let cam_origin = vec3<f32>(
        uniforms.camera_origin_x,
        uniforms.camera_origin_y,
        uniforms.camera_origin_z,
    );
    let cam_right = vec3<f32>(
        uniforms.camera_right_x,
        uniforms.camera_right_y,
        uniforms.camera_right_z,
    );
    let cam_up = vec3<f32>(
        uniforms.camera_up_x,
        uniforms.camera_up_y,
        uniforms.camera_up_z,
    );
    let cam_fwd = vec3<f32>(
        uniforms.camera_fwd_x,
        uniforms.camera_fwd_y,
        uniforms.camera_fwd_z,
    );
    let ray_dir = normalize(cam_fwd + cam_right * (ndc.x * aspect * fov) - cam_up * (ndc.y * fov));

    // O(1) fast-weight forward pass: no KV-cache read or write, fixed arithmetic count.
    let x_in = encode_dvsm_ray(cam_origin, ray_dir);

    var h0: array<f32, 16>;
    for (var o: u32 = 0u; o < DVSM_HIDDEN_DIM; o = o + 1u) {
        var acc = fast_weights[DVSM_L0_B_OFFSET + o];
        let row_base = DVSM_L0_W_OFFSET + o * DVSM_INPUT_DIM;
        for (var i: u32 = 0u; i < DVSM_INPUT_DIM; i = i + 1u) {
            acc = acc + fast_weights[row_base + i] * x_in[i];
        }
        h0[o] = silu_activation(acc);
    }

    var h1: array<f32, 16>;
    for (var o: u32 = 0u; o < DVSM_HIDDEN_DIM; o = o + 1u) {
        var acc = fast_weights[DVSM_L1_B_OFFSET + o];
        let row_base = DVSM_L1_W_OFFSET + o * DVSM_HIDDEN_DIM;
        for (var i: u32 = 0u; i < DVSM_HIDDEN_DIM; i = i + 1u) {
            acc = acc + fast_weights[row_base + i] * h0[i];
        }
        // Residual skip inside hidden layer stabilizes baked fast-weight interpolation.
        h1[o] = silu_activation(acc) + 0.25 * h0[o];
    }

    var raw_out: array<f32, 4>;
    for (var o: u32 = 0u; o < DVSM_OUTPUT_DIM; o = o + 1u) {
        var acc = fast_weights[DVSM_L2_B_OFFSET + o];
        let row_base = DVSM_L2_W_OFFSET + o * DVSM_HIDDEN_DIM;
        for (var i: u32 = 0u; i < DVSM_HIDDEN_DIM; i = i + 1u) {
            acc = acc + fast_weights[row_base + i] * h1[i];
        }
        raw_out[o] = acc;
    }

    let exposure = max(uniforms.exposure, 0.0);
    let max_rad = max(uniforms.max_radiance, 0.01);
    var sample: DvsmRadianceSample;
    sample.radiance_r = clamp(softplus_bounded(raw_out[0]) * exposure, 0.0, max_rad);
    sample.radiance_g = clamp(softplus_bounded(raw_out[1]) * exposure, 0.0, max_rad);
    sample.radiance_b = clamp(softplus_bounded(raw_out[2]) * exposure, 0.0, max_rad);
    sample.opacity = clamp(sigmoid_bounded(raw_out[3]), 0.0, 1.0);
    outputs[pixel_idx] = sample;
}
