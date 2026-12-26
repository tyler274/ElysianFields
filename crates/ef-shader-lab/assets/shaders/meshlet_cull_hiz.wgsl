// Portable two-pass frustum, backface normal-cone, and Hi-Z occlusion culling compute shader.
// Emits surviving cluster IDs and updates indirect draw/dispatch argument counters without
// relying on any non-portable WGSL extensions.

struct MeshletCullUniforms {
    frustum_planes: array<vec4<f32>, 6>,
    cam_pos_near: vec4<f32>,
    view_proj_row0: vec4<f32>,
    view_proj_row1: vec4<f32>,
    view_proj_row2: vec4<f32>,
    view_proj_row3: vec4<f32>,
    cluster_count: u32,
    hiz_width: u32,
    hiz_height: u32,
    hiz_mip_count: u32,
    pass_index: u32,
    max_visible: u32,
    depth_bias: f32,
    pad0: f32,
};

struct MeshletClusterGpu {
    center_x: f32,
    center_y: f32,
    center_z: f32,
    radius: f32,
    cone_axis_x: f32,
    cone_axis_y: f32,
    cone_axis_z: f32,
    cone_cutoff: f32,
    cluster_id: u32,
    lod_level: u32,
    flags: u32,
    pad0: u32,
};

const MAX_HIZ_MIPS: u32 = 12u;
const CONE_CULL_DISABLE_THRESHOLD: f32 = 0.999;

@group(0) @binding(0)
var<uniform> uniforms: MeshletCullUniforms;

@group(0) @binding(1)
var<storage, read> clusters: array<MeshletClusterGpu>;

@group(0) @binding(2)
var<storage, read> hiz_pyramid: array<f32>;

@group(0) @binding(3)
var<storage, read_write> visible_clusters: array<u32>;

// Indirect argument layout:
//   [0] = visible instance / dispatch group count
//   [1] = vertex or group Y count
//   [2] = first instance or group Z count
//   [3] = atomic visible cluster write cursor
@group(0) @binding(4)
var<storage, read_write> indirect_args: array<atomic<u32>>;

@group(0) @binding(5)
var<storage, read_write> occluded_flags: array<u32>;

fn sphere_in_frustum(center: vec3<f32>, radius: f32) -> bool {
    for (var i: u32 = 0u; i < 6u; i = i + 1u) {
        let plane = uniforms.frustum_planes[i];
        let signed_dist = dot(plane.xyz, center) + plane.w;
        if (signed_dist < -radius) {
            return false;
        }
    }
    return true;
}

fn cone_is_backfacing(center: vec3<f32>, radius: f32, axis: vec3<f32>, cutoff: f32) -> bool {
    if (cutoff >= CONE_CULL_DISABLE_THRESHOLD) {
        return false;
    }
    let to_center = center - uniforms.cam_pos_near.xyz;
    let dist = length(to_center);
    if (dist <= radius) {
        return false;
    }
    let threshold = cutoff * dist + radius * (1.0 + cutoff);
    return dot(to_center, axis) > threshold;
}

fn project_point(p: vec3<f32>) -> vec4<f32> {
    let h = vec4<f32>(p.x, p.y, p.z, 1.0);
    return vec4<f32>(
        dot(uniforms.view_proj_row0, h),
        dot(uniforms.view_proj_row1, h),
        dot(uniforms.view_proj_row2, h),
        dot(uniforms.view_proj_row3, h),
    );
}

fn sample_hiz_depth(uv: vec2<f32>, mip: u32) -> f32 {
    var mip_offset: u32 = 0u;
    var mip_w: u32 = max(uniforms.hiz_width, 1u);
    var mip_h: u32 = max(uniforms.hiz_height, 1u);

    let clamped_mip = min(mip, min(uniforms.hiz_mip_count, MAX_HIZ_MIPS) - 1u);
    for (var m: u32 = 0u; m < clamped_mip; m = m + 1u) {
        mip_offset = mip_offset + mip_w * mip_h;
        mip_w = max(mip_w >> 1u, 1u);
        mip_h = max(mip_h >> 1u, 1u);
    }

    let clamped_uv = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let px = min(u32(clamped_uv.x * f32(mip_w)), mip_w - 1u);
    let py = min(u32(clamped_uv.y * f32(mip_h)), mip_h - 1u);
    let linear_idx = mip_offset + py * mip_w + px;
    if (linear_idx >= arrayLength(&hiz_pyramid)) {
        return 1.0;
    }
    return hiz_pyramid[linear_idx];
}

fn is_occluded_by_hiz(center: vec3<f32>, radius: f32) -> bool {
    if (uniforms.hiz_width == 0u || uniforms.hiz_height == 0u || uniforms.hiz_mip_count == 0u) {
        return false;
    }
    let clip_center = project_point(center);
    if (clip_center.w <= max(uniforms.cam_pos_near.w, 0.001)) {
        return false;
    }

    // Build screen-space conservative AABB from the 8 sphere-enclosing cube corners.
    var uv_min = vec2<f32>(1.0, 1.0);
    var uv_max = vec2<f32>(0.0, 0.0);
    var min_depth: f32 = 1.0;

    for (var c: u32 = 0u; c < 8u; c = c + 1u) {
        let sx = select(-radius, radius, (c & 1u) != 0u);
        let sy = select(-radius, radius, (c & 2u) != 0u);
        let sz = select(-radius, radius, (c & 4u) != 0u);
        let corner = center + vec3<f32>(sx, sy, sz);
        let clip = project_point(corner);
        if (clip.w <= 0.001) {
            return false;
        }
        let inv_w = 1.0 / clip.w;
        let ndc = clip.xyz * inv_w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        uv_min = min(uv_min, uv);
        uv_max = max(uv_max, uv);
        min_depth = min(min_depth, clamp(ndc.z, 0.0, 1.0));
    }

    let extent_px = max(
        (uv_max.x - uv_min.x) * f32(uniforms.hiz_width),
        (uv_max.y - uv_min.y) * f32(uniforms.hiz_height),
    );
    let safe_extent = max(extent_px, 1.0);
    let raw_mip = u32(ceil(log2(safe_extent)));
    let max_mip = min(uniforms.hiz_mip_count, MAX_HIZ_MIPS) - 1u;
    let mip = min(raw_mip, max_mip);

    let d00 = sample_hiz_depth(vec2<f32>(uv_min.x, uv_min.y), mip);
    let d10 = sample_hiz_depth(vec2<f32>(uv_max.x, uv_min.y), mip);
    let d01 = sample_hiz_depth(vec2<f32>(uv_min.x, uv_max.y), mip);
    let d11 = sample_hiz_depth(vec2<f32>(uv_max.x, uv_max.y), mip);
    let occluder_depth = max(max(d00, d10), max(d01, d11));

    return min_depth > occluder_depth + uniforms.depth_bias;
}

@compute @workgroup_size(64, 1, 1)
fn cs_meshlet_cull_hiz(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if (idx >= uniforms.cluster_count || idx >= arrayLength(&clusters)) {
        return;
    }
    if (idx >= arrayLength(&occluded_flags)) {
        return;
    }
    if (arrayLength(&indirect_args) < 4u) {
        return;
    }

    // Pass 1 re-tests only clusters marked potentially occluded during Pass 0.
    if (uniforms.pass_index > 0u) {
        if (occluded_flags[idx] == 0u) {
            return;
        }
        occluded_flags[idx] = 0u;
    }

    let cluster = clusters[idx];
    let center = vec3<f32>(cluster.center_x, cluster.center_y, cluster.center_z);
    let radius = max(cluster.radius, 0.0);
    let cone_axis = vec3<f32>(cluster.cone_axis_x, cluster.cone_axis_y, cluster.cone_axis_z);

    if (!sphere_in_frustum(center, radius)) {
        if (uniforms.pass_index == 0u) {
            occluded_flags[idx] = 0u;
        }
        return;
    }

    if (cone_is_backfacing(center, radius, cone_axis, cluster.cone_cutoff)) {
        if (uniforms.pass_index == 0u) {
            occluded_flags[idx] = 0u;
        }
        return;
    }

    if (is_occluded_by_hiz(center, radius)) {
        if (uniforms.pass_index == 0u) {
            occluded_flags[idx] = 1u;
        }
        return;
    }

    if (uniforms.pass_index == 0u) {
        occluded_flags[idx] = 0u;
    }

    let write_slot = atomicAdd(&indirect_args[3], 1u);
    let cap = min(uniforms.max_visible, arrayLength(&visible_clusters));
    if (write_slot < cap) {
        visible_clusters[write_slot] = cluster.cluster_id;
        atomicMax(&indirect_args[0], write_slot + 1u);
    }
}
