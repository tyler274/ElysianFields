// Batched acoustic ray segment-vs-AABB and ray-vs-triangle intersection kernel
// with 3-band (250 Hz / 1 kHz / 4 kHz) energy-conserving absorption accumulation.
// Companion GPU accelerator for real-time spatial audio occlusion.

import package::common_math::{safe_normalize_or_up};

struct AcousticBatchUniforms {
    ray_count: u32,
    aabb_count: u32,
    tri_count: u32,
    flags: u32,
    t_min: f32,
    air_coeff_low: f32,
    air_coeff_mid: f32,
    air_coeff_high: f32,
};

struct AcousticRayGpu {
    origin_tmin: vec4<f32>,
    target_tmax: vec4<f32>,
};

struct AcousticAabbGpu {
    min_abs_low: vec4<f32>,
    max_abs_mid: vec4<f32>,
    band_params: vec4<f32>,
};

struct AcousticTriGpu {
    v0_abs_low: vec4<f32>,
    v1_abs_mid: vec4<f32>,
    v2_abs_high: vec4<f32>,
    tri_params: vec4<f32>,
};

struct AcousticRayResultGpu {
    attenuation_avg: vec4<f32>,
    hit_dist: f32,
    hit_count: u32,
    closest_prim_index: u32,
    closest_prim_kind: u32,
};

@group(0) @binding(0)
var<uniform> uniforms: AcousticBatchUniforms;

@group(0) @binding(1)
var<storage, read> rays: array<AcousticRayGpu>;

@group(0) @binding(2)
var<storage, read> aabbs: array<AcousticAabbGpu>;

@group(0) @binding(3)
var<storage, read> tris: array<AcousticTriGpu>;

@group(0) @binding(4)
var<storage, read_write> results: array<AcousticRayResultGpu>;

const INVALID_PRIM: u32 = 0xffffffffu;
const PRIM_NONE: u32 = 0u;
const PRIM_AABB: u32 = 1u;
const PRIM_TRI: u32 = 2u;
const DET_EPS: f32 = 1.0e-7;

fn intersect_slab_aabb(
    origin: vec3<f32>,
    dir: vec3<f32>,
    t_min_in: f32,
    t_max_in: f32,
    bmin: vec3<f32>,
    bmax: vec3<f32>,
) -> f32 {
    var tmin = max(t_min_in, 0.0);
    var tmax = t_max_in;

    // X axis
    if (abs(dir.x) <= 1.0e-8) {
        if (origin.x < bmin.x || origin.x > bmax.x) {
            return -1.0;
        }
    } else {
        let inv_d = 1.0 / dir.x;
        var t0 = (bmin.x - origin.x) * inv_d;
        var t1 = (bmax.x - origin.x) * inv_d;
        if (t0 > t1) {
            let tmp = t0;
            t0 = t1;
            t1 = tmp;
        }
        tmin = max(tmin, t0);
        tmax = min(tmax, t1);
        if (tmin > tmax) {
            return -1.0;
        }
    }

    // Y axis
    if (abs(dir.y) <= 1.0e-8) {
        if (origin.y < bmin.y || origin.y > bmax.y) {
            return -1.0;
        }
    } else {
        let inv_d = 1.0 / dir.y;
        var t0 = (bmin.y - origin.y) * inv_d;
        var t1 = (bmax.y - origin.y) * inv_d;
        if (t0 > t1) {
            let tmp = t0;
            t0 = t1;
            t1 = tmp;
        }
        tmin = max(tmin, t0);
        tmax = min(tmax, t1);
        if (tmin > tmax) {
            return -1.0;
        }
    }

    // Z axis
    if (abs(dir.z) <= 1.0e-8) {
        if (origin.z < bmin.z || origin.z > bmax.z) {
            return -1.0;
        }
    } else {
        let inv_d = 1.0 / dir.z;
        var t0 = (bmin.z - origin.z) * inv_d;
        var t1 = (bmax.z - origin.z) * inv_d;
        if (t0 > t1) {
            let tmp = t0;
            t0 = t1;
            t1 = tmp;
        }
        tmin = max(tmin, t0);
        tmax = min(tmax, t1);
        if (tmin > tmax) {
            return -1.0;
        }
    }

    if (tmax >= max(t_min_in, 0.0)) {
        return max(tmin, t_min_in);
    }
    return -1.0;
}

fn intersect_moller_trumbore(
    origin: vec3<f32>,
    dir: vec3<f32>,
    v0: vec3<f32>,
    v1: vec3<f32>,
    v2: vec3<f32>,
    t_min_in: f32,
    t_max_in: f32,
    double_sided: bool,
) -> f32 {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = cross(dir, e2);
    let det = dot(e1, h);

    if (double_sided) {
        if (abs(det) < DET_EPS) {
            return -1.0;
        }
    } else if (det < DET_EPS) {
        return -1.0;
    }

    let inv_det = 1.0 / det;
    let s = origin - v0;
    let u = inv_det * dot(s, h);
    if (u < 0.0 || u > 1.0) {
        return -1.0;
    }

    let q = cross(s, e1);
    let v = inv_det * dot(dir, q);
    if (v < 0.0 || u + v > 1.0) {
        return -1.0;
    }

    let t = inv_det * dot(e2, q);
    if (t < t_min_in || t > t_max_in) {
        return -1.0;
    }
    return t;
}

fn band_transmission(absorption: f32, floor_val: f32) -> f32 {
    let a = clamp(absorption, 0.0, 1.0);
    let f = clamp(floor_val, 0.0, 1.0);
    return clamp(max(1.0 - a, f), 0.0, 1.0);
}

@compute @workgroup_size(constants::SWARM_WORKGROUP_X, 1, 1)
fn cs_acoustic_ray_batch(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    let limit = min(uniforms.ray_count, min(arrayLength(&rays), arrayLength(&results)));
    if (idx >= limit) {
        return;
    }

    let ray = rays[idx];
    let origin = ray.origin_tmin.xyz;
    let end_pt = ray.target_tmax.xyz;
    let delta = end_pt - origin;
    let seg_len = length(delta);
    let max_dist = select(seg_len, min(seg_len, ray.target_tmax.w), ray.target_tmax.w > 0.0);
    let t_min = max(uniforms.t_min, max(ray.origin_tmin.w, 0.0));
    let dir = safe_normalize_or_up(delta);

    var gain = vec3<f32>(1.0, 1.0, 1.0);
    var closest_t = max_dist;
    var hit_count = 0u;
    var closest_prim = INVALID_PRIM;
    var closest_kind = PRIM_NONE;

    if (max_dist > t_min) {
        let aabb_lim = min(uniforms.aabb_count, arrayLength(&aabbs));
        for (var i = 0u; i < aabb_lim; i = i + 1u) {
            let box = aabbs[i];
            if (box.band_params.w <= 0.0) {
                continue;
            }
            let hit_t = intersect_slab_aabb(
                origin,
                dir,
                t_min,
                max_dist,
                box.min_abs_low.xyz,
                box.max_abs_mid.xyz,
            );
            if (hit_t >= 0.0) {
                let floor_v = box.band_params.y;
                let tx = vec3<f32>(
                    band_transmission(box.min_abs_low.w, floor_v),
                    band_transmission(box.max_abs_mid.w, floor_v),
                    band_transmission(box.band_params.x, floor_v),
                );
                gain = gain * tx;
                hit_count = hit_count + 1u;
                if (hit_t < closest_t) {
                    closest_t = hit_t;
                    closest_prim = i;
                    closest_kind = PRIM_AABB;
                }
            }
        }

        let global_double_sided = (uniforms.flags & 1u) != 0u;
        let tri_lim = min(uniforms.tri_count, arrayLength(&tris));
        for (var j = 0u; j < tri_lim; j = j + 1u) {
            let tri = tris[j];
            if (tri.tri_params.w <= 0.0) {
                continue;
            }
            let ds = global_double_sided || tri.tri_params.z > 0.5;
            let hit_t = intersect_moller_trumbore(
                origin,
                dir,
                tri.v0_abs_low.xyz,
                tri.v1_abs_mid.xyz,
                tri.v2_abs_high.xyz,
                t_min,
                max_dist,
                ds,
            );
            if (hit_t >= 0.0) {
                let floor_v = tri.tri_params.x;
                let tx = vec3<f32>(
                    band_transmission(tri.v0_abs_low.w, floor_v),
                    band_transmission(tri.v1_abs_mid.w, floor_v),
                    band_transmission(tri.v2_abs_high.w, floor_v),
                );
                gain = gain * tx;
                hit_count = hit_count + 1u;
                if (hit_t < closest_t) {
                    closest_t = hit_t;
                    closest_prim = j;
                    closest_kind = PRIM_TRI;
                }
            }
        }
    }

    // Optional exponential air absorption across 250 Hz / 1 kHz / 4 kHz bands.
    if ((uniforms.flags & 2u) != 0u && max_dist > 0.0) {
        let air_coeffs = max(
            vec3<f32>(uniforms.air_coeff_low, uniforms.air_coeff_mid, uniforms.air_coeff_high),
            vec3<f32>(0.0, 0.0, 0.0),
        );
        gain = gain * exp(-air_coeffs * max_dist);
    }

    gain = clamp(gain, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 1.0, 1.0));
    let perceptual_avg = clamp(0.2 * gain.x + 0.35 * gain.y + 0.45 * gain.z, 0.0, 1.0);

    var out: AcousticRayResultGpu;
    out.attenuation_avg = vec4<f32>(gain.x, gain.y, gain.z, perceptual_avg);
    out.hit_dist = closest_t;
    out.hit_count = hit_count;
    out.closest_prim_index = closest_prim;
    out.closest_prim_kind = closest_kind;
    results[idx] = out;
}
