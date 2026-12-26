// Portable Linear Swept Sphere (LSS) hair strand dynamics compute shader.
// Each invocation owns one full strand sequentially from root to tip:
// Verlet/XPBD prediction with gravity and wind, root-to-tip follow-the-leader (FTL)
// length projection, scalp capsule collision, specular tangent update, and NaN clamping.
// Uses pure WGSL control flow and storage arrays with zero hardware-only extensions.

struct HairUniforms {
    dt_secs: f32,
    damping: f32,
    strand_count: u32,
    nodes_per_strand: u32,
    gravity_x: f32,
    gravity_y: f32,
    gravity_z: f32,
    segment_length: f32,
    wind_x: f32,
    wind_y: f32,
    wind_z: f32,
    stretch_compliance: f32,
    collision_margin: f32,
    capsule_count: u32,
    root_radius: f32,
    tip_radius: f32,
};

// 48-byte 16-byte-aligned hair strand node record.
struct HairNodeGpu {
    // xyz = world position, w = inverse mass (0.0 for pinned root node)
    pos_inv_mass: vec4<f32>,
    // xyz = previous substep position, w = tapered LSS radius
    prev_pos_radius: vec4<f32>,
    // xyz = unit specular tangent, w = residual segment length error
    tangent_error: vec4<f32>,
};

// 32-byte 16-byte-aligned scalp/head capsule collider.
struct ScalpCapsuleGpu {
    // xyz = center_a, w = radius
    center_a_radius: vec4<f32>,
    // xyz = center_b, w = reserved
    center_b_pad: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: HairUniforms;

@group(0) @binding(1)
var<storage, read_write> nodes: array<HairNodeGpu>;

@group(0) @binding(2)
var<storage, read> capsules: array<ScalpCapsuleGpu>;

const EPS_LEN_SQ: f32 = 1.0e-12;
const MAX_ABS_COORD: f32 = 1.0e4;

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

fn safe_normalize(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let len_sq = dot(v, v);
    if (len_sq > EPS_LEN_SQ) {
        return v * inverseSqrt(len_sq);
    }
    return fallback;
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

fn project_scalp_capsules(point: vec3<f32>, margin: f32) -> vec3<f32> {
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

@compute @workgroup_size(64, 1, 1)
fn cs_lss_hair_strand_step(@builtin(global_invocation_id) gid: vec3<u32>) {
    let strand_idx = gid.x;
    let n_strands = uniforms.strand_count;
    let n_nodes = uniforms.nodes_per_strand;
    if (strand_idx >= n_strands || n_nodes < 2u) {
        return;
    }

    let base = strand_idx * n_nodes;
    if (base + n_nodes > arrayLength(&nodes)) {
        return;
    }

    let dt = max(sanitize_f32(uniforms.dt_secs, 1.0 / 120.0), 1.0e-5);
    let damp = clamp(sanitize_f32(uniforms.damping, 0.985), 0.0, 1.0);
    let rest_len = max(sanitize_f32(uniforms.segment_length, 0.03), 1.0e-4);
    let compliance = max(sanitize_f32(uniforms.stretch_compliance, 0.0), 0.0);
    let alpha_tilde = compliance / max(dt * dt, 1.0e-10);
    let gravity = sanitize_vec3(
        vec3<f32>(uniforms.gravity_x, uniforms.gravity_y, uniforms.gravity_z),
        vec3<f32>(0.0, -9.81, 0.0),
    );
    let wind = sanitize_vec3(
        vec3<f32>(uniforms.wind_x, uniforms.wind_y, uniforms.wind_z),
        vec3<f32>(0.0),
    );
    let root_r = max(sanitize_f32(uniforms.root_radius, 0.004), 1.0e-4);
    let tip_r = max(sanitize_f32(uniforms.tip_radius, 0.001), 1.0e-4);

    // 1. Keep root node pinned while sanitizing its position and tapered LSS radius.
    let root = nodes[base];
    let root_pos = clamp(sanitize_vec3(root.pos_inv_mass.xyz, vec3<f32>(0.0)), vec3<f32>(-MAX_ABS_COORD), vec3<f32>(MAX_ABS_COORD));
    nodes[base].pos_inv_mass = vec4<f32>(root_pos, 0.0);
    nodes[base].prev_pos_radius = vec4<f32>(root_pos, root_r);

    // 2. Verlet / semi-implicit Euler prediction for movable nodes.
    let accel = gravity + wind;
    for (var i = 1u; i < n_nodes; i = i + 1u) {
        let idx = base + i;
        var node = nodes[idx];
        let pos = sanitize_vec3(node.pos_inv_mass.xyz, root_pos);
        let prev = sanitize_vec3(node.prev_pos_radius.xyz, pos);
        let inv_mass = max(sanitize_f32(node.pos_inv_mass.w, 1.0), 0.0);
        let t_frac = f32(i) / f32(n_nodes - 1u);
        let radius = mix(root_r, tip_r, t_frac);

        if (inv_mass <= 0.0) {
            node.pos_inv_mass = vec4<f32>(pos, 0.0);
            node.prev_pos_radius = vec4<f32>(pos, radius);
            nodes[idx] = node;
            continue;
        }

        let vel = (pos - prev) * damp;
        let next_pos = clamp(
            sanitize_vec3(pos + vel + accel * (dt * dt), pos),
            vec3<f32>(-MAX_ABS_COORD),
            vec3<f32>(MAX_ABS_COORD),
        );
        node.pos_inv_mass = vec4<f32>(next_pos, inv_mass);
        node.prev_pos_radius = vec4<f32>(pos, radius);
        nodes[idx] = node;
    }

    // 3. Root-to-tip follow-the-leader (FTL) XPBD length projection + scalp capsule collision.
    var prev_node_pos = root_pos;
    for (var i = 1u; i < n_nodes; i = i + 1u) {
        let idx = base + i;
        let node = nodes[idx];
        let inv_mass = max(sanitize_f32(node.pos_inv_mass.w, 1.0), 0.0);
        let raw_pos = sanitize_vec3(node.pos_inv_mass.xyz, prev_node_pos + vec3<f32>(0.0, -rest_len, 0.0));
        var solved = raw_pos;

        if (inv_mass > 0.0) {
            let delta = raw_pos - prev_node_pos;
            let dist_sq = dot(delta, delta);
            var dir = vec3<f32>(0.0, -1.0, 0.0);
            var dist = 0.0;
            if (dist_sq > EPS_LEN_SQ) {
                dist = sqrt(dist_sq);
                dir = delta / dist;
            }
            let constraint = dist - rest_len;
            // One-sided root-anchored XPBD update along follow-the-leader direction.
            let stiffness = inv_mass / max(inv_mass + alpha_tilde, EPS_LEN_SQ);
            let target_pos = prev_node_pos + dir * (dist - constraint * stiffness);
            let margin = uniforms.collision_margin + node.prev_pos_radius.w;
            solved = project_scalp_capsules(
                clamp(sanitize_vec3(target_pos, raw_pos), vec3<f32>(-MAX_ABS_COORD), vec3<f32>(MAX_ABS_COORD)),
                margin,
            );
            // Re-project segment length after capsule contact so length stays tightly bounded.
            let post_delta = solved - prev_node_pos;
            let post_dir = safe_normalize(post_delta, dir);
            let post_candidate = prev_node_pos + post_dir * rest_len;
            solved = project_scalp_capsules(
                clamp(sanitize_vec3(post_candidate, solved), vec3<f32>(-MAX_ABS_COORD), vec3<f32>(MAX_ABS_COORD)),
                margin,
            );
        }

        nodes[idx].pos_inv_mass = vec4<f32>(solved, inv_mass);
        prev_node_pos = solved;
    }

    // 4. Update unit specular tangents and residual segment length errors.
    let seg0_dir = safe_normalize(nodes[base + 1u].pos_inv_mass.xyz - root_pos, vec3<f32>(0.0, -1.0, 0.0));
    let seg0_err = abs(length(nodes[base + 1u].pos_inv_mass.xyz - root_pos) - rest_len);
    nodes[base].tangent_error = vec4<f32>(seg0_dir, sanitize_f32(seg0_err, 0.0));

    for (var i = 1u; i < n_nodes; i = i + 1u) {
        let idx = base + i;
        let curr = nodes[idx].pos_inv_mass.xyz;
        let prev = nodes[idx - 1u].pos_inv_mass.xyz;
        let seg_vec = curr - prev;
        let seg_len = length(seg_vec);
        var tangent = safe_normalize(seg_vec, vec3<f32>(0.0, -1.0, 0.0));
        if (i + 1u < n_nodes) {
            let next_vec = nodes[idx + 1u].pos_inv_mass.xyz - curr;
            let next_dir = safe_normalize(next_vec, tangent);
            tangent = safe_normalize(tangent + next_dir, tangent);
        }
        let err = abs(seg_len - rest_len);
        nodes[idx].tangent_error = vec4<f32>(tangent, sanitize_f32(err, 0.0));
    }
}
