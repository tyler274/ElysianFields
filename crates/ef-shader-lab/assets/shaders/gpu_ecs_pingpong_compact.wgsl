// Portable GPU-resident ping-pong compaction compute shader.
// Copies surviving entities from the read SoA buffer to the write SoA buffer via an atomic append
// cursor, updates the dense entity indirection table, and derives indirect dispatch/draw arguments
// without host read-back or non-portable WGSL extensions.

struct CompactUniforms {
    table_capacity: u32,
    archetype_id: u32,
    max_entities: u32,
    workgroup_size: u32,
    sync_epoch: u32,
    flags: u32,
    pad0: u32,
    pad1: u32,
};

// 48-byte 16-byte-aligned packed particle record shared with gpu_ecs_swarm_step.wgsl.
struct SwarmParticleGpu {
    pos_life: vec4<f32>,
    vel_scale: vec4<f32>,
    entity_id: u32,
    alive_flag: u32,
    payload: u32,
    archetype_id: u32,
};

const UNASSIGNED_ENTITY_INDEX: u32 = 4294967295u;

@group(0) @binding(0)
var<uniform> uniforms: CompactUniforms;

@group(0) @binding(1)
var<storage, read> read_soa: array<SwarmParticleGpu>;

@group(0) @binding(2)
var<storage, read_write> write_soa: array<SwarmParticleGpu>;

// Dense entity indirection mapping: x = archetype_id (or UNASSIGNED), y = compacted row index.
@group(0) @binding(3)
var<storage, read_write> entity_table_row: array<vec2<u32>>;

@group(0) @binding(4)
var<storage, read_write> entity_alive: array<u32>;

// Compaction & indirect argument block:
//   [0] = read_live_count (input upper bound)
//   [1] = write_append_cursor (atomic output live count)
//   [2] = reclaimed_count (atomic count of logically deleted rows dropped)
//   [3] = next_dispatch_groups_x (atomicMax updated for indirect compute dispatch)
//   [4] = next_draw_instances (atomicMax updated for indirect instanced draw)
//   [5] = sync_epoch
@group(0) @binding(5)
var<storage, read_write> compact_args: array<atomic<u32>>;

@compute @workgroup_size(64, 1, 1)
fn cs_gpu_ecs_pingpong_compact(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (arrayLength(&compact_args) < 6u) {
        return;
    }

    let read_live_count = atomicLoad(&compact_args[0]);
    let upper_bound = min(read_live_count, min(uniforms.table_capacity, arrayLength(&read_soa)));
    if (idx >= upper_bound) {
        return;
    }

    let item = read_soa[idx];
    let eid = item.entity_id;
    let entity_in_bounds = eid < uniforms.max_entities
        && eid < arrayLength(&entity_table_row)
        && eid < arrayLength(&entity_alive);

    if (item.alive_flag == 0u) {
        if (entity_in_bounds) {
            entity_table_row[eid] = vec2<u32>(UNASSIGNED_ENTITY_INDEX, UNASSIGNED_ENTITY_INDEX);
            entity_alive[eid] = 0u;
        }
        atomicAdd(&compact_args[2], 1u);
        return;
    }

    let write_cap = min(uniforms.table_capacity, arrayLength(&write_soa));
    let dst_row = atomicAdd(&compact_args[1], 1u);
    if (dst_row >= write_cap) {
        return;
    }

    write_soa[dst_row] = item;
    if (entity_in_bounds) {
        entity_table_row[eid] = vec2<u32>(uniforms.archetype_id, dst_row);
        entity_alive[eid] = 1u;
    }

    let safe_wg = max(uniforms.workgroup_size, 1u);
    let needed_groups = (dst_row / safe_wg) + 1u;
    atomicMax(&compact_args[3], needed_groups);
    atomicMax(&compact_args[4], dst_row + 1u);
}
