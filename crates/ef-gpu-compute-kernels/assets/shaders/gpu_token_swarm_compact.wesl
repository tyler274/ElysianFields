// 10,000-element tabletop token swarm visibility and alive predicate compaction
// kernel with zero-CPU-stall atomic indirect dispatch buffer update.
// Authored in native Bevy 0.20 WESL module syntax.

import package::common_math::{safe_normalize_or_up};

struct TokenCompactUniforms {
    camera_pos_max_dist: vec4<f32>,
    camera_fwd_min_cos: vec4<f32>,
    box_half_extents: vec4<f32>,
    token_count: u32,
    vertex_count: u32,
    min_stack_count: u32,
    flags: u32,
};

struct TokenSwarmRecordGpu {
    pos_radius: vec4<f32>,
    stats_tint: vec4<f32>,
    entity_id: u32,
    bucket_id: u32,
    stack_count: u32,
    alive_flag: u32,
};

@group(0) @binding(0)
var<uniform> uniforms: TokenCompactUniforms;

@group(0) @binding(1)
var<storage, read> tokens: array<TokenSwarmRecordGpu>;

@group(0) @binding(2)
var<storage, read_write> visible_indices: array<u32>;

// Indirect draw arguments layout (DrawIndirectArgs, zero CPU stall):
//   [0] = vertex_count (initialized by thread 0)
//   [1] = instance_count (atomically incremented per visible alive token)
//   [2] = first_vertex (0)
//   [3] = first_instance (0)
@group(0) @binding(3)
var<storage, read_write> dispatch_args: array<atomic<u32>>;

// Compaction telemetry counters:
//   [0] = total_alive
//   [1] = total_visible (matches dispatch_args[1])
//   [2] = culled_dead
//   [3] = culled_frustum
@group(0) @binding(4)
var<storage, read_write> counters: array<atomic<u32>>;

@compute @workgroup_size(constants::SWARM_WORKGROUP_X, 1, 1)
fn cs_token_swarm_compact(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (arrayLength(&dispatch_args) < 4u || arrayLength(&counters) < 4u) {
        return;
    }

    if (idx == 0u) {
        atomicStore(&dispatch_args[0], uniforms.vertex_count);
        atomicStore(&dispatch_args[2], 0u);
        atomicStore(&dispatch_args[3], 0u);
    }

    let limit = min(uniforms.token_count, arrayLength(&tokens));
    if (idx >= limit) {
        return;
    }

    let tok = tokens[idx];
    let require_min_stack = (uniforms.flags & 4u) != 0u;
    let min_stack = select(1u, max(uniforms.min_stack_count, 1u), require_min_stack);
    let is_alive = tok.alive_flag != 0u && tok.stack_count >= min_stack;

    if (!is_alive) {
        atomicAdd(&counters[2], 1u);
        return;
    }

    atomicAdd(&counters[0], 1u);

    let cam_pos = uniforms.camera_pos_max_dist.xyz;
    let max_dist = max(uniforms.camera_pos_max_dist.w, 0.001);
    let cam_fwd = safe_normalize_or_up(uniforms.camera_fwd_min_cos.xyz);
    let min_cos = clamp(uniforms.camera_fwd_min_cos.w, -1.0, 1.0);
    let box_half = max(uniforms.box_half_extents.xyz, vec3<f32>(0.0, 0.0, 0.0));

    let pos = tok.pos_radius.xyz;
    let radius = max(tok.pos_radius.w, 0.0);
    let offset = pos - cam_pos;
    let dist = length(offset);

    var visible = true;

    // 1. Spherical distance clip.
    if (dist > max_dist + radius) {
        visible = false;
    }

    // 2. Optional cone frustum visibility test (flags bit 0).
    if (visible && (uniforms.flags & 1u) != 0u && dist > radius + 1.0e-5) {
        let dir = offset * (1.0 / dist);
        let forward_proj = dot(offset, cam_fwd);
        if (forward_proj < -radius) {
            visible = false;
        } else if (dot(dir, cam_fwd) < min_cos) {
            visible = false;
        }
    }

    // 3. Optional axis-aligned world box clip (flags bit 1).
    if (visible && (uniforms.flags & 2u) != 0u) {
        let outside_x = abs(pos.x) > box_half.x + radius;
        let outside_y = abs(pos.y) > box_half.y + radius;
        let outside_z = abs(pos.z) > box_half.z + radius;
        if (outside_x || outside_y || outside_z) {
            visible = false;
        }
    }

    if (!visible) {
        atomicAdd(&counters[3], 1u);
        return;
    }

    let slot = atomicAdd(&dispatch_args[1], 1u);
    atomicAdd(&counters[1], 1u);
    if (slot < arrayLength(&visible_indices)) {
        visible_indices[slot] = tok.entity_id;
    }
}
