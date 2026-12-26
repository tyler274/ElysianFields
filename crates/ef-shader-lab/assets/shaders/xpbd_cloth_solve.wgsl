// Portable XPBD cloth constraint solver compute shader.
// Performs race-free ping-pong prediction (gravity, wind, damping, pin mask, capsule collision)
// and Jacobi distance + shear + 2-hop bend constraint projection with NaN/Inf clamping.
// Uses pure WGSL control flow and storage arrays with zero hardware-only extensions.

struct ClothUniforms {
    dt_secs: f32,
    damping: f32,
    grid_width: u32,
    grid_height: u32,
    gravity_x: f32,
    gravity_y: f32,
    gravity_z: f32,
    rest_length: f32,
    wind_x: f32,
    wind_y: f32,
    wind_z: f32,
    stretch_compliance: f32,
    bend_compliance: f32,
    collision_margin: f32,
    capsule_count: u32,
    phase_index: u32,
};

// 48-byte 16-byte-aligned cloth vertex record.
struct ClothVertexGpu {
    // xyz = world position, w = inverse mass (0.0 for pinned vertices)
    pos_inv_mass: vec4<f32>,
    // xyz = previous substep position, w = pin mask (> 0.5 means pinned)
    prev_pos_pin: vec4<f32>,
    // xyz = velocity estimate, w = max normalized constraint error on this vertex
    vel_error: vec4<f32>,
};

// 32-byte 16-byte-aligned capsule collider matching BodyCapsule in ef-cloth-hair-sim.
struct ClothCapsuleGpu {
    // xyz = center_a, w = radius
    center_a_radius: vec4<f32>,
    // xyz = center_b, w = reserved
    center_b_pad: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: ClothUniforms;

@group(0) @binding(1)
var<storage, read> src_vertices: array<ClothVertexGpu>;

@group(0) @binding(2)
var<storage, read_write> dst_vertices: array<ClothVertexGpu>;

@group(0) @binding(3)
var<storage, read> capsules: array<ClothCapsuleGpu>;

const EPS_LEN_SQ: f32 = 1.0e-12;
const MAX_ABS_COORD: f32 = 1.0e4;
const MAX_ABS_SPEED: f32 = 1.0e2;
const JACOBI_RELAX: f32 = 1.25;
const SQRT2: f32 = 1.41421356;

fn sanitize_f32(v: f32, fallback: f32) -> f32 {
    if (v >= -MAX_ABS_COORD && v <= MAX_ABS_COORD) {
        return v;
    }
    return fallback;
}

fn sanitize_vec3(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        sanitize_f32(v.x, fallback.x),
        sanitize_f32(v.y, fallback.y),
        sanitize_f32(v.z, fallback.z),
    );
}

fn clamp_vec3(v: vec3<f32>, limit: f32) -> vec3<f32> {
    return clamp(v, vec3<f32>(-limit), vec3<f32>(limit));
}

fn fallback_normal(ab: vec3<f32>) -> vec3<f32> {
    if (abs(ab.y) <= abs(ab.x) && abs(ab.y) <= abs(ab.z)) {
        return vec3<f32>(0.0, 1.0, 0.0);
    }
    if (abs(ab.x) <= abs(ab.z)) {
        return vec3<f32>(1.0, 0.0, 0.0);
    }
    return vec3<f32>(0.0, 0.0, 1.0);
}

fn project_capsules(point: vec3<f32>, margin: f32) -> vec3<f32> {
    var p = point;
    let safe_margin = max(sanitize_f32(margin, 0.0), 0.0);
    let count = min(uniforms.capsule_count, arrayLength(&capsules));
    for (var i = 0u; i < count; i = i + 1u) {
        let cap = capsules[i];
        let a = sanitize_vec3(cap.center_a_radius.xyz, vec3<f32>(0.0));
        let b = sanitize_vec3(cap.center_b_pad.xyz, a);
        let radius = max(sanitize_f32(cap.center_a_radius.w, 0.0), 0.0);
        let min_dist = radius + safe_margin;

        let ab = b - a;
        let ab_len_sq = dot(ab, ab);
        var t = 0.0;
        if (ab_len_sq > EPS_LEN_SQ) {
            t = clamp(dot(p - a, ab) / ab_len_sq, 0.0, 1.0);
        }
        let closest = a + ab * t;
        let delta = p - closest;
        let dist_sq = dot(delta, delta);
        if (dist_sq < min_dist * min_dist) {
            if (dist_sq > EPS_LEN_SQ) {
                p = closest + delta * (min_dist * inverseSqrt(dist_sq));
            } else {
                p = closest + fallback_normal(ab) * min_dist;
            }
        }
    }
    return sanitize_vec3(p, point);
}

fn accumulate_xpbd_pair(
    pos_a: vec3<f32>,
    w_a: f32,
    neighbor_idx: u32,
    rest_len: f32,
    alpha_tilde: f32,
    corr_sum: ptr<function, vec3<f32>>,
    corr_count: ptr<function, f32>,
    max_err: ptr<function, f32>,
) {
    let other = src_vertices[neighbor_idx];
    let pos_b = sanitize_vec3(other.pos_inv_mass.xyz, pos_a);
    let w_b = max(sanitize_f32(other.pos_inv_mass.w, 0.0), 0.0);
    let w_sum = w_a + w_b + alpha_tilde;
    if (w_a <= 0.0 || w_sum <= EPS_LEN_SQ) {
        return;
    }

    let delta = pos_b - pos_a;
    let dist_sq = dot(delta, delta);
    if (!(dist_sq > EPS_LEN_SQ)) {
        return;
    }
    let dist = sqrt(dist_sq);
    let constraint = dist - rest_len;
    let safe_rest = max(rest_len, 1.0e-5);
    let rel_err = abs(constraint) / safe_rest;
    if (rel_err > *max_err) {
        *max_err = rel_err;
    }

    // Jacobi XPBD correction for endpoint A (zero-lag lambda per substep iteration).
    let d_lambda = -constraint / w_sum;
    let grad = delta / dist;
    let delta_a = -(grad * (d_lambda * w_a));
    *corr_sum = *corr_sum + sanitize_vec3(delta_a, vec3<f32>(0.0));
    *corr_count = *corr_count + 1.0;
}

@compute @workgroup_size(64, 1, 1)
fn cs_xpbd_cloth_solve(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    let width = uniforms.grid_width;
    let height = uniforms.grid_height;
    let total = min(width * height, min(arrayLength(&src_vertices), arrayLength(&dst_vertices)));
    if (idx >= total || width == 0u || height == 0u) {
        return;
    }

    var v = src_vertices[idx];
    let pos = clamp_vec3(sanitize_vec3(v.pos_inv_mass.xyz, vec3<f32>(0.0)), MAX_ABS_COORD);
    let prev = clamp_vec3(sanitize_vec3(v.prev_pos_pin.xyz, pos), MAX_ABS_COORD);
    let inv_mass = max(sanitize_f32(v.pos_inv_mass.w, 0.0), 0.0);
    let pin_mask = sanitize_f32(v.prev_pos_pin.w, 0.0);
    let is_pinned = pin_mask > 0.5 || inv_mass <= 0.0;

    if (is_pinned) {
        v.pos_inv_mass = vec4<f32>(pos, 0.0);
        v.prev_pos_pin = vec4<f32>(pos, 1.0);
        v.vel_error = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        dst_vertices[idx] = v;
        return;
    }

    let dt = max(sanitize_f32(uniforms.dt_secs, 1.0 / 480.0), 1.0e-5);
    let damp = clamp(sanitize_f32(uniforms.damping, 0.99), 0.0, 1.0);

    // Phase 0: semi-implicit Euler prediction with gravity, wind, damping, and capsule projection.
    if (uniforms.phase_index == 0u) {
        let gravity = sanitize_vec3(
            vec3<f32>(uniforms.gravity_x, uniforms.gravity_y, uniforms.gravity_z),
            vec3<f32>(0.0, -9.81, 0.0),
        );
        let wind = sanitize_vec3(
            vec3<f32>(uniforms.wind_x, uniforms.wind_y, uniforms.wind_z),
            vec3<f32>(0.0),
        );
        let raw_vel = (pos - prev) * (damp / dt);
        let vel = clamp_vec3(sanitize_vec3(raw_vel + (gravity + wind) * dt, vec3<f32>(0.0)), MAX_ABS_SPEED);
        let predicted = project_capsules(
            clamp_vec3(sanitize_vec3(pos + vel * dt, pos), MAX_ABS_COORD),
            uniforms.collision_margin,
        );

        v.pos_inv_mass = vec4<f32>(predicted, inv_mass);
        v.prev_pos_pin = vec4<f32>(pos, 0.0);
        v.vel_error = vec4<f32>(vel, 0.0);
        dst_vertices[idx] = v;
        return;
    }

    // Phase 1+: Jacobi XPBD structural, shear, and 2-hop bend constraint solve.
    let gx = idx % width;
    let gy = idx / width;
    let rest = max(sanitize_f32(uniforms.rest_length, 0.05), 1.0e-4);
    let diag_rest = rest * SQRT2;
    let bend_rest = rest * 2.0;
    let dt_sq = max(dt * dt, 1.0e-10);
    let stretch_alpha = max(sanitize_f32(uniforms.stretch_compliance, 0.0), 0.0) / dt_sq;
    let bend_alpha = max(sanitize_f32(uniforms.bend_compliance, 0.0), 0.0) / dt_sq;

    var corr_sum = vec3<f32>(0.0);
    var corr_count = 0.0;
    var max_err = 0.0;

    // 4-neighbor structural distance constraints.
    if (gx > 0u) {
        accumulate_xpbd_pair(pos, inv_mass, idx - 1u, rest, stretch_alpha, &corr_sum, &corr_count, &max_err);
    }
    if (gx + 1u < width) {
        accumulate_xpbd_pair(pos, inv_mass, idx + 1u, rest, stretch_alpha, &corr_sum, &corr_count, &max_err);
    }
    if (gy > 0u) {
        accumulate_xpbd_pair(pos, inv_mass, idx - width, rest, stretch_alpha, &corr_sum, &corr_count, &max_err);
    }
    if (gy + 1u < height) {
        accumulate_xpbd_pair(pos, inv_mass, idx + width, rest, stretch_alpha, &corr_sum, &corr_count, &max_err);
    }

    // 4-neighbor diagonal shear constraints.
    if (gx > 0u && gy > 0u) {
        accumulate_xpbd_pair(pos, inv_mass, idx - width - 1u, diag_rest, stretch_alpha, &corr_sum, &corr_count, &max_err);
    }
    if (gx + 1u < width && gy > 0u) {
        accumulate_xpbd_pair(pos, inv_mass, idx - width + 1u, diag_rest, stretch_alpha, &corr_sum, &corr_count, &max_err);
    }
    if (gx > 0u && gy + 1u < height) {
        accumulate_xpbd_pair(pos, inv_mass, idx + width - 1u, diag_rest, stretch_alpha, &corr_sum, &corr_count, &max_err);
    }
    if (gx + 1u < width && gy + 1u < height) {
        accumulate_xpbd_pair(pos, inv_mass, idx + width + 1u, diag_rest, stretch_alpha, &corr_sum, &corr_count, &max_err);
    }

    // 4-neighbor 2-hop axial bend constraints.
    if (gx >= 2u) {
        accumulate_xpbd_pair(pos, inv_mass, idx - 2u, bend_rest, bend_alpha, &corr_sum, &corr_count, &max_err);
    }
    if (gx + 2u < width) {
        accumulate_xpbd_pair(pos, inv_mass, idx + 2u, bend_rest, bend_alpha, &corr_sum, &corr_count, &max_err);
    }
    if (gy >= 2u) {
        accumulate_xpbd_pair(pos, inv_mass, idx - width * 2u, bend_rest, bend_alpha, &corr_sum, &corr_count, &max_err);
    }
    if (gy + 2u < height) {
        accumulate_xpbd_pair(pos, inv_mass, idx + width * 2u, bend_rest, bend_alpha, &corr_sum, &corr_count, &max_err);
    }

    var solved = pos;
    if (corr_count > 0.0) {
        let delta = corr_sum * (JACOBI_RELAX / corr_count);
        solved = clamp_vec3(sanitize_vec3(pos + delta, pos), MAX_ABS_COORD);
    }
    solved = project_capsules(solved, uniforms.collision_margin);

    let vel = clamp_vec3(sanitize_vec3((solved - prev) / dt, vec3<f32>(0.0)), MAX_ABS_SPEED);
    v.pos_inv_mass = vec4<f32>(solved, inv_mass);
    v.prev_pos_pin = vec4<f32>(prev, 0.0);
    v.vel_error = vec4<f32>(vel, sanitize_f32(max_err, 0.0));
    dst_vertices[idx] = v;
}
