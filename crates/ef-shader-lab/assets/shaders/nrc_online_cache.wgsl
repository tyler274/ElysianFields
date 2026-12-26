// Online Neural Radiance Cache (NRC) query and bounded tile-budget update compute shader.
// Enforces deterministic spatial voxel hashing, Rec. 709 firefly clamping, and EMA blending.

struct NrcUniforms {
    dispatch_width: u32,
    dispatch_height: u32,
    table_size: u32,
    tile_budget: u32,
    frame_index: u32,
    ema_alpha: f32,
    firefly_clamp: f32,
    voxel_scale: f32,
};

struct NrcVoxelEntry {
    key_hash: u32,
    radiance_r: f32,
    radiance_g: f32,
    radiance_b: f32,
    sample_count: u32,
    last_access_frame: u32,
    flags: u32,
    pad: u32,
};

struct NrcQueryRecord {
    pos_x: f32,
    pos_y: f32,
    pos_z: f32,
    lod: u32,
    out_r: f32,
    out_g: f32,
    out_b: f32,
    hit: u32,
};

struct NrcTrainingSample {
    pos_x: f32,
    pos_y: f32,
    pos_z: f32,
    lod: u32,
    rad_r: f32,
    rad_g: f32,
    rad_b: f32,
    valid: u32,
};

struct NrcBudgetCounters {
    updates_this_tile: atomic<u32>,
    evictions_total: atomic<u32>,
};

@group(0) @binding(0)
var<uniform> uniforms: NrcUniforms;

@group(0) @binding(1)
var<storage, read_write> hash_table: array<NrcVoxelEntry>;

@group(0) @binding(2)
var<storage, read_write> queries: array<NrcQueryRecord>;

@group(0) @binding(3)
var<storage, read> training_samples: array<NrcTrainingSample>;

@group(0) @binding(4)
var<storage, read_write> budget: NrcBudgetCounters;

fn hash_voxel_key(pos: vec3<f32>, lod: u32, voxel_scale: f32) -> u32 {
    let lod_divisor = f32(1u << min(lod, 6u));
    let scale = max(voxel_scale, 0.001) / lod_divisor;
    let gx = u32(floor(pos.x * scale));
    let gy = u32(floor(pos.y * scale));
    let gz = u32(floor(pos.z * scale));

    var h = gx * 73856093u;
    h = h ^ (gy * 19349663u);
    h = h ^ (gz * 83492791u);
    h = h ^ (lod * 2654435761u);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    return h | 1u;
}

fn clamp_firefly(rgb: vec3<f32>, max_lum: f32) -> vec3<f32> {
    let safe = max(rgb, vec3<f32>(0.0));
    let lum = 0.2126 * safe.x + 0.7152 * safe.y + 0.0722 * safe.z;
    let limit = max(max_lum, 0.5);
    if (lum > limit) {
        return safe * (limit / lum);
    }
    return safe;
}

@compute @workgroup_size(8, 8, 1)
fn cs_nrc_query(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= uniforms.dispatch_width || gid.y >= uniforms.dispatch_height) {
        return;
    }

    let idx = gid.y * uniforms.dispatch_width + gid.x;
    if (idx >= arrayLength(&queries) || uniforms.table_size == 0u) {
        return;
    }

    var q = queries[idx];
    let key = hash_voxel_key(vec3<f32>(q.pos_x, q.pos_y, q.pos_z), q.lod, uniforms.voxel_scale);
    let table_cap = min(uniforms.table_size, arrayLength(&hash_table));
    let slot = key % table_cap;

    let entry = hash_table[slot];
    if (entry.key_hash == key && entry.sample_count > 0u) {
        q.out_r = entry.radiance_r;
        q.out_g = entry.radiance_g;
        q.out_b = entry.radiance_b;
        q.hit = 1u;
        hash_table[slot].last_access_frame = uniforms.frame_index;
    } else {
        q.out_r = 0.0;
        q.out_g = 0.0;
        q.out_b = 0.0;
        q.hit = 0u;
    }
    queries[idx] = q;
}

@compute @workgroup_size(8, 8, 1)
fn cs_nrc_update(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= uniforms.dispatch_width || gid.y >= uniforms.dispatch_height) {
        return;
    }

    let idx = gid.y * uniforms.dispatch_width + gid.x;
    if (idx >= arrayLength(&training_samples) || uniforms.table_size == 0u) {
        return;
    }

    let sample = training_samples[idx];
    if (sample.valid == 0u) {
        return;
    }

    let ticket = atomicAdd(&budget.updates_this_tile, 1u);
    if (ticket >= uniforms.tile_budget) {
        return;
    }

    let key = hash_voxel_key(
        vec3<f32>(sample.pos_x, sample.pos_y, sample.pos_z),
        sample.lod,
        uniforms.voxel_scale,
    );
    let table_cap = min(uniforms.table_size, arrayLength(&hash_table));
    let slot = key % table_cap;
    let clamped = clamp_firefly(vec3<f32>(sample.rad_r, sample.rad_g, sample.rad_b), uniforms.firefly_clamp);
    let alpha = clamp(uniforms.ema_alpha, 0.01, 1.0);

    var entry = hash_table[slot];
    if (entry.key_hash == key && entry.sample_count > 0u) {
        let blended = mix(vec3<f32>(entry.radiance_r, entry.radiance_g, entry.radiance_b), clamped, alpha);
        entry.radiance_r = blended.x;
        entry.radiance_g = blended.y;
        entry.radiance_b = blended.z;
        entry.sample_count = entry.sample_count + 1u;
        entry.last_access_frame = uniforms.frame_index;
    } else {
        if (entry.sample_count > 0u) {
            atomicAdd(&budget.evictions_total, 1u);
        }
        entry.key_hash = key;
        entry.radiance_r = clamped.x;
        entry.radiance_g = clamped.y;
        entry.radiance_b = clamped.z;
        entry.sample_count = 1u;
        entry.last_access_frame = uniforms.frame_index;
        entry.flags = sample.lod & 0xFFu;
        entry.pad = 0u;
    }
    hash_table[slot] = entry;
}
