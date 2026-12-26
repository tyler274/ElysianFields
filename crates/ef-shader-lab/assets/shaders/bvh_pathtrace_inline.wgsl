// Portable inline BVH traversal, shadow occlusion, and diffuse bounce compute shader.
// Uses pure WGSL control flow and storage arrays with zero hardware ray-query extensions.

struct PathtraceUniforms {
    width: u32,
    height: u32,
    node_count: u32,
    triangle_count: u32,
    max_bounces: u32,
    frame_index: u32,
    fov_scale: f32,
    sun_intensity: f32,
    camera_origin_x: f32,
    camera_origin_y: f32,
    camera_origin_z: f32,
    pad0: f32,
    sun_dir_x: f32,
    sun_dir_y: f32,
    sun_dir_z: f32,
    pad1: f32,
};

struct BvhNodeGpu {
    min_x: f32,
    min_y: f32,
    min_z: f32,
    left_or_start: u32,
    max_x: f32,
    max_y: f32,
    max_z: f32,
    right_or_count_leaf: u32,
};

struct TriangleGpu {
    v0_x: f32,
    v0_y: f32,
    v0_z: f32,
    material_id: u32,
    v1_x: f32,
    v1_y: f32,
    v1_z: f32,
    pad0: u32,
    v2_x: f32,
    v2_y: f32,
    v2_z: f32,
    pad1: u32,
};

struct RayOutput {
    color_r: f32,
    color_g: f32,
    color_b: f32,
    hit_t: f32,
    normal_x: f32,
    normal_y: f32,
    normal_z: f32,
    material_id: u32,
};

struct HitInfo {
    hit: u32,
    t: f32,
    u: f32,
    v: f32,
    normal: vec3<f32>,
    material_id: u32,
};

@group(0) @binding(0)
var<uniform> uniforms: PathtraceUniforms;

@group(0) @binding(1)
var<storage, read> bvh_nodes: array<BvhNodeGpu>;

@group(0) @binding(2)
var<storage, read> triangles: array<TriangleGpu>;

@group(0) @binding(3)
var<storage, read_write> outputs: array<RayOutput>;

fn slab_hit(axis_o: f32, axis_d: f32, bmin: f32, bmax: f32, t_enter: ptr<function, f32>, t_exit: ptr<function, f32>) -> bool {
    if (abs(axis_d) < 1.0e-6) {
        return axis_o >= bmin && axis_o <= bmax;
    }
    let inv_d = 1.0 / axis_d;
    var t0 = (bmin - axis_o) * inv_d;
    var t1 = (bmax - axis_o) * inv_d;
    if (t0 > t1) {
        let tmp = t0;
        t0 = t1;
        t1 = tmp;
    }
    *t_enter = max(*t_enter, t0);
    *t_exit = min(*t_exit, t1);
    return *t_exit >= *t_enter;
}

fn intersect_aabb(origin: vec3<f32>, dir: vec3<f32>, bmin: vec3<f32>, bmax: vec3<f32>, t_min: f32, t_max: f32) -> bool {
    var t_enter = t_min;
    var t_exit = t_max;
    if (!slab_hit(origin.x, dir.x, bmin.x, bmax.x, &t_enter, &t_exit)) {
        return false;
    }
    if (!slab_hit(origin.y, dir.y, bmin.y, bmax.y, &t_enter, &t_exit)) {
        return false;
    }
    return slab_hit(origin.z, dir.z, bmin.z, bmax.z, &t_enter, &t_exit);
}

fn intersect_triangle(
    origin: vec3<f32>,
    dir: vec3<f32>,
    tri: TriangleGpu,
    t_min: f32,
    t_max: f32,
) -> HitInfo {
    var result: HitInfo;
    result.hit = 0u;
    result.t = t_max;
    result.u = 0.0;
    result.v = 0.0;
    result.normal = vec3<f32>(0.0, 1.0, 0.0);
    result.material_id = 0u;

    let v0 = vec3<f32>(tri.v0_x, tri.v0_y, tri.v0_z);
    let v1 = vec3<f32>(tri.v1_x, tri.v1_y, tri.v1_z);
    let v2 = vec3<f32>(tri.v2_x, tri.v2_y, tri.v2_z);

    let edge1 = v1 - v0;
    let edge2 = v2 - v0;
    let pvec = cross(dir, edge2);
    let det = dot(edge1, pvec);
    if (abs(det) < 1.0e-6) {
        return result;
    }

    let inv_det = 1.0 / det;
    let tvec = origin - v0;
    let u = dot(tvec, pvec) * inv_det;
    if (u < 0.0 || u > 1.0) {
        return result;
    }

    let qvec = cross(tvec, edge1);
    let v = dot(dir, qvec) * inv_det;
    if (v < 0.0 || (u + v) > 1.0) {
        return result;
    }

    let t = dot(edge2, qvec) * inv_det;
    if (t >= t_min && t <= t_max) {
        result.hit = 1u;
        result.t = t;
        result.u = u;
        result.v = v;
        result.normal = normalize(cross(edge1, edge2));
        result.material_id = tri.material_id;
    }
    return result;
}

fn trace_bvh(origin: vec3<f32>, dir: vec3<f32>, t_min: f32, t_max: f32, any_hit: bool) -> HitInfo {
    var best: HitInfo;
    best.hit = 0u;
    best.t = t_max;
    best.u = 0.0;
    best.v = 0.0;
    best.normal = vec3<f32>(0.0, 1.0, 0.0);
    best.material_id = 0u;

    let node_cap = min(uniforms.node_count, arrayLength(&bvh_nodes));
    let tri_cap = min(uniforms.triangle_count, arrayLength(&triangles));
    if (node_cap == 0u || tri_cap == 0u) {
        return best;
    }

    var stack: array<u32, 32>;
    var sp: u32 = 1u;
    stack[0] = 0u;

    var steps: u32 = 0u;
    loop {
        if (sp == 0u || steps >= 256u) {
            break;
        }
        steps = steps + 1u;
        sp = sp - 1u;
        let node_idx = stack[sp];
        if (node_idx >= node_cap) {
            continue;
        }

        let node = bvh_nodes[node_idx];
        let bmin = vec3<f32>(node.min_x, node.min_y, node.min_z);
        let bmax = vec3<f32>(node.max_x, node.max_y, node.max_z);
        if (!intersect_aabb(origin, dir, bmin, bmax, t_min, best.t)) {
            continue;
        }

        let is_leaf = (node.right_or_count_leaf & 0x80000000u) != 0u;
        if (is_leaf) {
            let start = node.left_or_start;
            let count = node.right_or_count_leaf & 0x7FFFFFFFu;
            let end_idx = min(start + count, tri_cap);
            for (var i: u32 = start; i < end_idx; i = i + 1u) {
                let candidate = intersect_triangle(origin, dir, triangles[i], t_min, best.t);
                if (candidate.hit != 0u) {
                    best = candidate;
                    if (any_hit) {
                        return best;
                    }
                }
            }
        } else {
            let left = node.left_or_start;
            let right = node.right_or_count_leaf & 0x7FFFFFFFu;
            if (sp + 2u <= 32u) {
                stack[sp] = right;
                stack[sp + 1u] = left;
                sp = sp + 2u;
            }
        }
    }
    return best;
}

fn sky_radiance(dir: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    let up = clamp(dir.y * 0.5 + 0.5, 0.0, 1.0);
    let zenith = vec3<f32>(0.12, 0.24, 0.48);
    let horizon = vec3<f32>(0.72, 0.78, 0.88);
    let sun_glow = pow(max(dot(dir, sun_dir), 0.0), 32.0) * 1.8;
    return mix(horizon, zenith, up) + vec3<f32>(1.0, 0.92, 0.78) * sun_glow;
}

fn material_albedo(material_id: u32) -> vec3<f32> {
    let m = material_id % 4u;
    if (m == 0u) {
        return vec3<f32>(0.76, 0.74, 0.70);
    }
    if (m == 1u) {
        return vec3<f32>(0.68, 0.28, 0.26);
    }
    if (m == 2u) {
        return vec3<f32>(0.24, 0.42, 0.68);
    }
    return vec3<f32>(0.28, 0.58, 0.42);
}

@compute @workgroup_size(8, 8, 1)
fn cs_bvh_pathtrace(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= uniforms.width || gid.y >= uniforms.height) {
        return;
    }

    let pixel_idx = gid.y * uniforms.width + gid.x;
    if (pixel_idx >= arrayLength(&outputs)) {
        return;
    }

    let uv = (vec2<f32>(f32(gid.x), f32(gid.y)) + vec2<f32>(0.5)) / vec2<f32>(f32(uniforms.width), f32(uniforms.height));
    let aspect = f32(uniforms.width) / max(f32(uniforms.height), 1.0);
    let ndc = uv * 2.0 - vec2<f32>(1.0);
    let cam_origin = vec3<f32>(uniforms.camera_origin_x, uniforms.camera_origin_y, uniforms.camera_origin_z);
    let sun_dir = normalize(vec3<f32>(uniforms.sun_dir_x, uniforms.sun_dir_y, uniforms.sun_dir_z));

    var ray_origin = cam_origin;
    var ray_dir = normalize(vec3<f32>(ndc.x * aspect * uniforms.fov_scale, -ndc.y * uniforms.fov_scale, -1.0));

    var throughput = vec3<f32>(1.0);
    var radiance = vec3<f32>(0.0);
    var first_t = -1.0;
    var first_normal = vec3<f32>(0.0, 1.0, 0.0);
    var first_mat = 0u;

    let bounce_cap = min(max(uniforms.max_bounces, 1u), 4u);
    for (var bounce: u32 = 0u; bounce < bounce_cap; bounce = bounce + 1u) {
        let hit = trace_bvh(ray_origin, ray_dir, 0.001, 1000.0, false);
        if (hit.hit == 0u) {
            radiance = radiance + throughput * sky_radiance(ray_dir, sun_dir);
            break;
        }

        if (bounce == 0u) {
            first_t = hit.t;
            first_normal = hit.normal;
            first_mat = hit.material_id;
        }

        let hit_pos = ray_origin + ray_dir * hit.t;
        var n = hit.normal;
        if (dot(n, ray_dir) > 0.0) {
            n = -n;
        }

        let albedo = material_albedo(hit.material_id);
        let ndotl = max(dot(n, sun_dir), 0.0);
        if (ndotl > 0.0) {
            let shadow = trace_bvh(hit_pos + n * 0.002, sun_dir, 0.001, 1000.0, true);
            if (shadow.hit == 0u) {
                radiance = radiance + throughput * albedo * ndotl * max(uniforms.sun_intensity, 0.0);
            }
        }

        throughput = throughput * albedo * 0.85;
        let bounce_dir = normalize(n + reflect(ray_dir, n) * 0.35);
        ray_origin = hit_pos + n * 0.002;
        ray_dir = bounce_dir;
    }

    var out: RayOutput;
    out.color_r = radiance.x;
    out.color_g = radiance.y;
    out.color_b = radiance.z;
    out.hit_t = first_t;
    out.normal_x = first_normal.x;
    out.normal_y = first_normal.y;
    out.normal_z = first_normal.z;
    out.material_id = first_mat;
    outputs[pixel_idx] = out;
}
