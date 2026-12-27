// Clean-room DLSS 5 spatiotemporal neural ray reconstruction shader.
// Explicitly forbids spatial radius halving to preserve native-resolution
// specular, subsurface, hosiery weave, and gemstone refraction micro-detail.

struct Dlss5RayReconUniforms {
    width: u32,
    height: u32,
    frame_index: u32,
    reset_history: u32,
    temporal_alpha_min: f32,
    temporal_alpha_max: f32,
    reactive_weight: f32,
    transparency_preserve_weight: f32,
    micro_detail_strength: f32,
    max_output_radiance: f32,
    forbid_spatial_radius_halving: u32,
    pad0: u32,
    jitter_and_pad: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: Dlss5RayReconUniforms;
@group(0) @binding(1) var<storage, read> current_radiance: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> history_radiance: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> guide_signals: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read_write> recon_out: array<vec4<f32>>;

fn is_finite_f32(x: f32) -> bool {
    return (x == x) && (abs(x) < 3.402823e38);
}

fn safe_nonneg(x: f32, upper: f32) -> f32 {
    if (!is_finite_f32(x)) {
        return 0.0;
    }
    return clamp(x, 0.0, upper);
}

fn safe_rgb(c: vec3<f32>, upper: f32) -> vec3<f32> {
    return vec3<f32>(
        safe_nonneg(c.x, upper),
        safe_nonneg(c.y, upper),
        safe_nonneg(c.z, upper),
    );
}

fn load_curr_clamped(x: i32, y: i32, max_w: i32, max_h: i32, upper: f32) -> vec3<f32> {
    let cx = u32(clamp(x, 0, max_w));
    let cy = u32(clamp(y, 0, max_h));
    let idx = cy * params.width + cx;
    if (idx >= arrayLength(&current_radiance)) {
        return vec3<f32>(0.0);
    }
    return safe_rgb(current_radiance[idx].rgb, upper);
}

@compute @workgroup_size(8, 8, 1)
fn cs_dlss5_neural_ray_recon(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (params.width == 0u || params.height == 0u || params.width > 16384u || params.height > 16384u) {
        return;
    }
    if (gid.x >= params.width || gid.y >= params.height) {
        return;
    }
    let idx = gid.y * params.width + gid.x;
    if (idx >= arrayLength(&current_radiance) || idx >= arrayLength(&guide_signals) || idx >= arrayLength(&recon_out)) {
        return;
    }

    let max_rad = max(safe_nonneg(params.max_output_radiance, 64.0), 0.001);
    let curr = safe_rgb(current_radiance[idx].rgb, max_rad);
    let guide = guide_signals[idx];
    let reactive = safe_nonneg(guide.z, 1.0);
    let transparency_mask = safe_nonneg(guide.w, 1.0);

    // Native-resolution 3x3 neighborhood bounds (NO spatial radius halving).
    let max_w = i32(params.width) - 1;
    let max_h = i32(params.height) - 1;
    let px = i32(gid.x);
    let py = i32(gid.y);
    var n_min = curr;
    var n_max = curr;
    var n_avg = vec3<f32>(0.0);
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let s = load_curr_clamped(px + dx, py + dy, max_w, max_h, max_rad);
            n_min = min(n_min, s);
            n_max = max(n_max, s);
            n_avg = n_avg + s;
        }
    }
    n_avg = n_avg / 9.0;

    // Gentle native-resolution micro-detail sharpening against 3x3 mean.
    let detail_k = safe_nonneg(params.micro_detail_strength, 1.0);
    let sharpened = safe_rgb(curr + (curr - n_avg) * (detail_k * 0.25), max_rad);

    // Signal policy violation explicitly via confidence = 0.0 if spatial radius halving is enabled.
    if (params.forbid_spatial_radius_halving == 0u) {
        recon_out[idx] = vec4<f32>(sharpened, 0.0);
        return;
    }

    if (params.reset_history != 0u) {
        recon_out[idx] = vec4<f32>(sharpened, 1.0);
        return;
    }

    // Clamp motion vector to safe finite pixel range before signed integer conversion.
    let mv_bound_x = f32(params.width);
    let mv_bound_y = f32(params.height);
    let mv_x = select(0.0, clamp(guide.x, -mv_bound_x, mv_bound_x), is_finite_f32(guide.x));
    let mv_y = select(0.0, clamp(guide.y, -mv_bound_y, mv_bound_y), is_finite_f32(guide.y));
    let prev_x = px - i32(round(mv_x));
    let prev_y = py - i32(round(mv_y));
    let in_bounds = prev_x >= 0 && prev_y >= 0 && prev_x <= max_w && prev_y <= max_h;
    if (!in_bounds) {
        recon_out[idx] = vec4<f32>(sharpened, 1.0);
        return;
    }

    let hist_idx = u32(prev_y) * params.width + u32(prev_x);
    if (hist_idx >= arrayLength(&history_radiance)) {
        recon_out[idx] = vec4<f32>(sharpened, 1.0);
        return;
    }
    let raw_hist = safe_rgb(history_radiance[hist_idx].rgb, max_rad);
    let clamped_hist = clamp(raw_hist, n_min, n_max);

    let a_min = safe_nonneg(params.temporal_alpha_min, 1.0);
    let a_max = max(a_min, safe_nonneg(params.temporal_alpha_max, 1.0));
    let rw = safe_nonneg(params.reactive_weight, 1.0);
    let tw = safe_nonneg(params.transparency_preserve_weight, 1.0);

    // Higher reactive or hosiery/gemstone transparency mask shifts weight toward current sample.
    let blend_to_curr = clamp(a_min + (a_max - a_min) * max(reactive * rw, transparency_mask * tw), a_min, 1.0);
    let resolved = safe_rgb(mix(clamped_hist, sharpened, blend_to_curr), max_rad);
    let confidence = clamp(1.0 - blend_to_curr * 0.5, 0.0, 1.0);
    recon_out[idx] = vec4<f32>(resolved, confidence);
}
