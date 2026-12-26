// Portable analytic ray-Linear Swept Sphere (LSS / tapered round-cone capsule)
// intersection compute shader for hair strands and hosiery cords.
// Uses pure WGSL control flow and storage arrays with zero hardware-only extensions.

struct LssUniforms {
    width: u32,
    height: u32,
    segment_count: u32,
    frame_index: u32,
    camera_origin_x: f32,
    camera_origin_y: f32,
    camera_origin_z: f32,
    fov_scale: f32,
    light_dir_x: f32,
    light_dir_y: f32,
    light_dir_z: f32,
    t_max: f32,
    background_r: f32,
    background_g: f32,
    background_b: f32,
    t_min: f32,
};

struct LssSegmentGpu {
    p0_x: f32,
    p0_y: f32,
    p0_z: f32,
    r0: f32,
    p1_x: f32,
    p1_y: f32,
    p1_z: f32,
    r1: f32,
    strand_id: u32,
    material_id: u32,
    flags: u32,
    pad: u32,
};

struct LssHitOutput {
    hit_t: f32,
    u_param: f32,
    normal_x: f32,
    normal_y: f32,
    normal_z: f32,
    radiance_r: f32,
    radiance_g: f32,
    radiance_b: f32,
    strand_id: u32,
    material_id: u32,
    hit_flag: u32,
    pad: u32,
};

struct LssHit {
    hit: u32,
    t: f32,
    u_param: f32,
    normal: vec3<f32>,
    tangent: vec3<f32>,
    strand_id: u32,
    material_id: u32,
};

@group(0) @binding(0)
var<uniform> uniforms: LssUniforms;

@group(0) @binding(1)
var<storage, read> segments: array<LssSegmentGpu>;

@group(0) @binding(2)
var<storage, read_write> outputs: array<LssHitOutput>;

fn slab_overlap(
    axis_o: f32,
    axis_d: f32,
    bmin: f32,
    bmax: f32,
    t_enter: ptr<function, f32>,
    t_exit: ptr<function, f32>,
) -> bool {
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

fn intersect_lss_aabb(
    ro: vec3<f32>,
    rd: vec3<f32>,
    p0: vec3<f32>,
    r0: f32,
    p1: vec3<f32>,
    r1: f32,
    t_min: f32,
    t_max: f32,
) -> bool {
    let bmin = min(p0 - vec3<f32>(r0), p1 - vec3<f32>(r1));
    let bmax = max(p0 + vec3<f32>(r0), p1 + vec3<f32>(r1));
    var t_enter = t_min;
    var t_exit = t_max;
    if (!slab_overlap(ro.x, rd.x, bmin.x, bmax.x, &t_enter, &t_exit)) {
        return false;
    }
    if (!slab_overlap(ro.y, rd.y, bmin.y, bmax.y, &t_enter, &t_exit)) {
        return false;
    }
    return slab_overlap(ro.z, rd.z, bmin.z, bmax.z, &t_enter, &t_exit);
}

fn test_endcap_sphere(
    ro: vec3<f32>,
    rd: vec3<f32>,
    center: vec3<f32>,
    radius: f32,
    u_fixed: f32,
    t_min: f32,
    tangent: vec3<f32>,
    strand_id: u32,
    material_id: u32,
    best: ptr<function, LssHit>,
) {
    let oc = ro - center;
    let b = dot(oc, rd);
    let c = dot(oc, oc) - radius * radius;
    let disc = b * b - c;
    if (disc < 0.0) {
        return;
    }
    let root = sqrt(disc);
    var t = -b - root;
    if (t < t_min || t > (*best).t) {
        t = -b + root;
    }
    if (t >= t_min && t < (*best).t) {
        let hit_pos = ro + rd * t;
        let inv_r = 1.0 / max(radius, 1.0e-6);
        (*best).hit = 1u;
        (*best).t = t;
        (*best).u_param = u_fixed;
        (*best).normal = normalize((hit_pos - center) * inv_r);
        (*best).tangent = tangent;
        (*best).strand_id = strand_id;
        (*best).material_id = material_id;
    }
}

fn intersect_lss_segment(
    ro: vec3<f32>,
    rd: vec3<f32>,
    seg: LssSegmentGpu,
    t_min: f32,
    t_max: f32,
) -> LssHit {
    var best: LssHit;
    best.hit = 0u;
    best.t = t_max;
    best.u_param = 0.0;
    best.normal = vec3<f32>(0.0, 1.0, 0.0);
    best.tangent = vec3<f32>(0.0, 1.0, 0.0);
    best.strand_id = 0u;
    best.material_id = 0u;

    let p0 = vec3<f32>(seg.p0_x, seg.p0_y, seg.p0_z);
    let p1 = vec3<f32>(seg.p1_x, seg.p1_y, seg.p1_z);
    let r0 = max(seg.r0, 1.0e-5);
    let r1 = max(seg.r1, 1.0e-5);

    if (!intersect_lss_aabb(ro, rd, p0, r0, p1, r1, t_min, t_max)) {
        return best;
    }

    let ba = p1 - p0;
    let l2 = dot(ba, ba);
    if (l2 < 1.0e-8) {
        let r_max = max(r0, r1);
        test_endcap_sphere(
            ro,
            rd,
            p0,
            r_max,
            0.0,
            t_min,
            vec3<f32>(0.0, 1.0, 0.0),
            seg.strand_id,
            seg.material_id,
            &best,
        );
        return best;
    }

    let tangent = ba * inverseSqrt(l2);

    // Analytic envelope of spheres S(s) = (p0 + s*ba, r0 - s*(r0 - r1)), s in [0, 1].
    // Eliminating s via d/ds (|oa + t*rd - s*ba|^2 - r(s)^2) = 0 yields the exact
    // quadratic for the lateral tapered frustum.
    let rr = r0 - r1;
    let a2 = l2 - rr * rr;
    if (a2 > 1.0e-6) {
        let oa = ro - p0;
        let y0 = dot(oa, ba) - r0 * rr;
        let y1 = dot(rd, ba);
        let qa = a2 * dot(rd, rd) - y1 * y1;
        let qb = a2 * dot(oa, rd) - y0 * y1;
        let qc = a2 * (dot(oa, oa) - r0 * r0) - y0 * y0;
        let disc = qb * qb - qa * qc;

        if (disc >= 0.0 && abs(qa) > 1.0e-7) {
            let root = sqrt(disc);
            let inv_qa = 1.0 / qa;
            let t_cand_a = (-qb - root) * inv_qa;
            let t_cand_b = (-qb + root) * inv_qa;
            let t_near = min(t_cand_a, t_cand_b);
            let t_far = max(t_cand_a, t_cand_b);

            var t_cone = t_near;
            if (t_cone < t_min) {
                t_cone = t_far;
            }
            if (t_cone >= t_min && t_cone < best.t) {
                let s = (y0 + t_cone * y1) / a2;
                if (s >= 0.0 && s <= 1.0) {
                    let hit_pos = ro + rd * t_cone;
                    let center = p0 + ba * s;
                    best.hit = 1u;
                    best.t = t_cone;
                    best.u_param = s;
                    best.normal = normalize(hit_pos - center);
                    best.tangent = tangent;
                    best.strand_id = seg.strand_id;
                    best.material_id = seg.material_id;
                }
            }
        }
    }

    // Check rounded endcap spheres for s == 0 and s == 1 (also handles enclosed spheres).
    test_endcap_sphere(ro, rd, p0, r0, 0.0, t_min, tangent, seg.strand_id, seg.material_id, &best);
    test_endcap_sphere(ro, rd, p1, r1, 1.0, t_min, tangent, seg.strand_id, seg.material_id, &best);
    return best;
}

fn shade_lss_fiber(hit: LssHit, view_dir: vec3<f32>, light_dir: vec3<f32>) -> vec3<f32> {
    let mat_slot = hit.material_id % 3u;
    var base_albedo = vec3<f32>(0.24, 0.16, 0.14);
    if (mat_slot == 1u) {
        base_albedo = vec3<f32>(0.68, 0.56, 0.42);
    } else if (mat_slot == 2u) {
        base_albedo = vec3<f32>(0.14, 0.14, 0.18);
    }

    let ndotl = max(dot(hit.normal, light_dir), 0.0);
    let h_dir = normalize(view_dir + light_dir);
    let t_dot_h = clamp(dot(hit.tangent, h_dir), -1.0, 1.0);
    let sin_th = sqrt(max(1.0 - t_dot_h * t_dot_h, 0.0));
    let kajiya_spec = pow(sin_th, 18.0) * 0.42;

    // Subtle tip taper darkening for hair/cord strand depth separation.
    let strand_ao = mix(0.65, 1.0, hit.u_param);
    let diffuse = base_albedo * (0.22 + 0.78 * ndotl) * strand_ao;
    let spec_tint = vec3<f32>(0.95, 0.90, 0.85) * kajiya_spec * (0.35 + 0.65 * ndotl);
    return clamp(diffuse + spec_tint, vec3<f32>(0.0), vec3<f32>(4.0));
}

@compute @workgroup_size(8, 8, 1)
fn cs_lss_intersect(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= uniforms.width || gid.y >= uniforms.height) {
        return;
    }

    let pixel_idx = gid.y * uniforms.width + gid.x;
    if (pixel_idx >= arrayLength(&outputs)) {
        return;
    }

    let dims = vec2<f32>(f32(max(uniforms.width, 1u)), f32(max(uniforms.height, 1u)));
    let uv = (vec2<f32>(f32(gid.x), f32(gid.y)) + vec2<f32>(0.5)) / dims;
    let aspect = dims.x / dims.y;
    let ndc = uv * 2.0 - vec2<f32>(1.0);
    let fov = max(uniforms.fov_scale, 0.05);

    let ro = vec3<f32>(
        uniforms.camera_origin_x,
        uniforms.camera_origin_y,
        uniforms.camera_origin_z,
    );
    let rd = normalize(vec3<f32>(ndc.x * aspect * fov, -ndc.y * fov, -1.0));
    let light_dir = normalize(vec3<f32>(
        uniforms.light_dir_x,
        uniforms.light_dir_y,
        uniforms.light_dir_z,
    ));

    let t_min = max(uniforms.t_min, 1.0e-4);
    let t_max = max(uniforms.t_max, t_min + 1.0e-3);
    let seg_cap = min(uniforms.segment_count, arrayLength(&segments));

    var closest: LssHit;
    closest.hit = 0u;
    closest.t = t_max;
    closest.u_param = 0.0;
    closest.normal = vec3<f32>(0.0, 1.0, 0.0);
    closest.tangent = vec3<f32>(0.0, 1.0, 0.0);
    closest.strand_id = 0u;
    closest.material_id = 0u;

    for (var i: u32 = 0u; i < seg_cap; i = i + 1u) {
        let candidate = intersect_lss_segment(ro, rd, segments[i], t_min, closest.t);
        if (candidate.hit != 0u && candidate.t < closest.t) {
            closest = candidate;
        }
    }

    var out: LssHitOutput;
    if (closest.hit != 0u) {
        let rgb = shade_lss_fiber(closest, -rd, light_dir);
        out.hit_t = closest.t;
        out.u_param = closest.u_param;
        out.normal_x = closest.normal.x;
        out.normal_y = closest.normal.y;
        out.normal_z = closest.normal.z;
        out.radiance_r = rgb.x;
        out.radiance_g = rgb.y;
        out.radiance_b = rgb.z;
        out.strand_id = closest.strand_id;
        out.material_id = closest.material_id;
        out.hit_flag = 1u;
        out.pad = 0u;
    } else {
        out.hit_t = -1.0;
        out.u_param = 0.0;
        out.normal_x = 0.0;
        out.normal_y = 1.0;
        out.normal_z = 0.0;
        out.radiance_r = uniforms.background_r;
        out.radiance_g = uniforms.background_g;
        out.radiance_b = uniforms.background_b;
        out.strand_id = 0u;
        out.material_id = 0u;
        out.hit_flag = 0u;
        out.pad = 0u;
    }
    outputs[pixel_idx] = out;
}
