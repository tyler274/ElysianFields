// Path-traced tabletop collectible card foil, bevel, soft area light, and
// Fresnel clearcoat bounce compute shader.
// Strictly core WGSL (no optional extensions) for portable naga 30.0.2 compilation.

struct TabletopPathtraceUniforms {
    width: u32,               // offset 0
    height: u32,              // offset 4
    samples_per_pixel: u32,   // offset 8
    max_bounces: u32,         // offset 12
    foil_intensity: f32,      // offset 16
    bevel_width: f32,         // offset 20
    coat_ior: f32,            // offset 24
    coat_roughness: f32,      // offset 28
    area_light_x: f32,        // offset 32
    area_light_y: f32,        // offset 36
    area_light_z: f32,        // offset 40
    area_light_radius: f32,   // offset 44
    exposure: f32,            // offset 48
    hue_shift: f32,           // offset 52
    seed: u32,                // offset 56
    pad0: u32,                // offset 60
};

@group(0) @binding(0)
var<uniform> uniforms: TabletopPathtraceUniforms;

@group(0) @binding(1)
var<storage, read_write> out_rgba: array<u32>;

@group(0) @binding(2)
var<storage, read_write> out_hdr: array<vec4<f32>>;

struct HitInfo {
    hit: u32,
    t: f32,
    surface_id: u32, // 0=sky, 1=table, 2=card0(matte), 3=card1(holo), 4=card2(gold_foil)
    u: f32,
    v: f32,
    px: f32,
    py: f32,
    pz: f32,
    nx: f32,
    ny: f32,
    nz: f32,
};

fn safe_finite(x: f32, fallback: f32) -> f32 {
    let ok = (x == x) && (abs(x) < 1.0e12);
    return select(fallback, x, ok);
}

fn clamp_rgb_finite(c: vec3<f32>) -> vec3<f32> {
    let r = clamp(safe_finite(c.x, 0.0), 0.0, 64.0);
    let g = clamp(safe_finite(c.y, 0.0), 0.0, 64.0);
    let b = clamp(safe_finite(c.z, 0.0), 0.0, 64.0);
    return vec3<f32>(r, g, b);
}

fn safe_normalize(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let len2 = dot(v, v);
    if (len2 > 1.0e-12) {
        return v * (1.0 / sqrt(len2));
    }
    return fallback;
}

fn pcg_hash(state: u32) -> u32 {
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn rand01(state: u32) -> f32 {
    let h = pcg_hash(state);
    return f32(h & 0x00ffffffu) * (1.0 / 16777216.0);
}

fn linear_to_srgb_ch(x: f32) -> f32 {
    let c = clamp(safe_finite(x, 0.0), 0.0, 1.0);
    if (c <= 0.0031308) {
        return c * 12.92;
    }
    return 1.055 * pow(max(c, 0.000001), 1.0 / 2.4) - 0.055;
}

fn pack_rgba8(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let rb = u32(clamp(floor(r * 255.0 + 0.5), 0.0, 255.0));
    let gb = u32(clamp(floor(g * 255.0 + 0.5), 0.0, 255.0));
    let bb = u32(clamp(floor(b * 255.0 + 0.5), 0.0, 255.0));
    let ab = u32(clamp(floor(a * 255.0 + 0.5), 0.0, 255.0));
    return rb | (gb << 8u) | (bb << 16u) | (ab << 24u);
}

fn schlick_fresnel_vec3(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    let omc = clamp(1.0 - cos_theta, 0.0, 1.0);
    let omc2 = omc * omc;
    let omc5 = omc2 * omc2 * omc;
    return f0 + (vec3<f32>(1.0) - f0) * omc5;
}

fn schlick_fresnel_scalar(cos_theta: f32, f0: f32) -> f32 {
    let omc = clamp(1.0 - cos_theta, 0.0, 1.0);
    let omc2 = omc * omc;
    return f0 + (1.0 - f0) * (omc2 * omc2 * omc);
}

fn spectral_iridescence(phase: f32) -> vec3<f32> {
    let tau = 6.2831853;
    let rgb = 0.5 + 0.5 * cos(tau * (phase + vec3<f32>(0.0, 0.3333333, 0.6666667)));
    return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn ggx_d(ndoth: f32, roughness: f32) -> f32 {
    let a = max(roughness * roughness, 0.02);
    let a2 = a * a;
    let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    return a2 / max(3.1415926 * d * d, 0.0002);
}

fn smoothstep_manual(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = max(edge1 - edge0, 1.0e-5);
    let t = clamp((x - edge0) / span, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn test_card(
    ro: vec3<f32>,
    rd: vec3<f32>,
    cx: f32,
    cz: f32,
    card_h: f32,
    half_w: f32,
    half_d: f32,
    yaw: f32,
    surface_id: u32,
    best_in: HitInfo,
) -> HitInfo {
    var best = best_in;
    if (abs(rd.y) < 1.0e-6) {
        return best;
    }
    let t = (card_h - ro.y) / rd.y;
    if (t <= 0.001 || t >= best.t) {
        return best;
    }
    let p = ro + rd * t;
    let dx = p.x - cx;
    let dz = p.z - cz;
    let cs = cos(yaw);
    let sn = sin(yaw);
    let lx = dx * cs + dz * sn;
    let lz = -dx * sn + dz * cs;
    if (abs(lx) <= half_w && abs(lz) <= half_d) {
        best.hit = 1u;
        best.t = t;
        best.surface_id = surface_id;
        best.u = clamp((lx / half_w) * 0.5 + 0.5, 0.0, 1.0);
        best.v = clamp((lz / half_d) * 0.5 + 0.5, 0.0, 1.0);
        best.px = p.x;
        best.py = p.y;
        best.pz = p.z;
        best.nx = 0.0;
        best.ny = 1.0;
        best.nz = 0.0;
    }
    return best;
}

fn trace_scene(ro: vec3<f32>, rd: vec3<f32>) -> HitInfo {
    var best: HitInfo;
    best.hit = 0u;
    best.t = 100.0;
    best.surface_id = 0u;
    best.u = 0.0;
    best.v = 0.0;
    best.px = 0.0;
    best.py = 0.0;
    best.pz = 0.0;
    best.nx = 0.0;
    best.ny = 1.0;
    best.nz = 0.0;

    // Tabletop plane y = 0.0
    if (abs(rd.y) > 1.0e-6) {
        let t_table = -ro.y / rd.y;
        if (t_table > 0.001 && t_table < best.t) {
            let p = ro + rd * t_table;
            if (abs(p.x) < 12.0 && abs(p.z) < 12.0) {
                best.hit = 1u;
                best.t = t_table;
                best.surface_id = 1u;
                best.u = p.x * 0.25 + 0.5;
                best.v = p.z * 0.25 + 0.5;
                best.px = p.x;
                best.py = 0.0;
                best.pz = p.z;
                best.nx = 0.0;
                best.ny = 1.0;
                best.nz = 0.0;
            }
        }
    }

    // Three elevated tabletop cards with distinct yaw angles and finishes.
    best = test_card(ro, rd, -1.35, 0.12, 0.08, 0.56, 0.78, -0.14, 2u, best);
    best = test_card(ro, rd, 0.0, -0.05, 0.12, 0.58, 0.80, 0.05, 3u, best);
    best = test_card(ro, rd, 1.35, 0.14, 0.09, 0.56, 0.78, 0.16, 4u, best);
    return best;
}

fn eval_sky_and_area_light(rd: vec3<f32>) -> vec3<f32> {
    let up = clamp(rd.y, 0.0, 1.0);
    let zenith = vec3<f32>(0.08, 0.11, 0.18);
    let horizon = vec3<f32>(0.16, 0.13, 0.11);
    let base_sky = mix(horizon, zenith, sqrt(up));
    let light_dir = safe_normalize(
        vec3<f32>(uniforms.area_light_x, uniforms.area_light_y, uniforms.area_light_z),
        vec3<f32>(0.3, 0.9, 0.2),
    );
    let cos_l = dot(rd, light_dir);
    let soft_edge = clamp(0.92 - clamp(uniforms.area_light_radius, 0.05, 1.5) * 0.18, 0.55, 0.96);
    let panel = smoothstep_manual(soft_edge, soft_edge + 0.06, cos_l);
    let warm_light = vec3<f32>(2.4, 2.2, 1.95) * panel;
    return clamp_rgb_finite(base_sky + warm_light);
}

fn eval_table_albedo(px: f32, pz: f32) -> vec3<f32> {
    let weave_a = sin(px * 42.0) * sin(pz * 42.0);
    let weave_b = cos((px + pz) * 28.0);
    let felt = 0.92 + 0.05 * weave_a + 0.03 * weave_b;
    let r = sqrt(px * px + pz * pz);
    let mat_ring = smoothstep_manual(2.35, 2.48, r);
    let dark_velvet = vec3<f32>(0.07, 0.11, 0.14) * felt;
    let outer_wood = vec3<f32>(0.14, 0.09, 0.06) * (0.88 + 0.12 * sin(px * 18.0 + sin(pz * 4.0)));
    return mix(dark_velvet, outer_wood, mat_ring);
}

fn card_bevel_normal(u: f32, v: f32, bevel_w: f32) -> vec3<f32> {
    let bw = clamp(bevel_w, 0.02, 0.18);
    let edge_u = min(u, 1.0 - u);
    let edge_v = min(v, 1.0 - v);
    let edge = min(edge_u, edge_v);
    let outer_bevel = 1.0 - smoothstep_manual(0.0, bw, edge);
    let inner_dist = abs(edge - 0.13);
    let inner_bevel = 1.0 - smoothstep_manual(0.0, bw * 0.55, inner_dist);
    let sx = select(-1.0, 1.0, u < 0.5);
    let sz = select(-1.0, 1.0, v < 0.5);
    let tilt_outer = outer_bevel * 0.42;
    let tilt_inner = inner_bevel * 0.24;
    let nx = sx * (select(0.0, tilt_outer, edge_u <= edge_v) + select(0.0, tilt_inner, edge_u <= edge_v));
    let nz = sz * (select(0.0, tilt_outer, edge_v < edge_u) + select(0.0, tilt_inner, edge_v < edge_u));
    return safe_normalize(vec3<f32>(nx, 1.0, nz), vec3<f32>(0.0, 1.0, 0.0));
}

fn shade_card_surface(
    hit: HitInfo,
    v_dir: vec3<f32>,
    l_dir: vec3<f32>,
    l_dist: f32,
) -> vec3<f32> {
    let bw = clamp(uniforms.bevel_width, 0.02, 0.18);
    let n = card_bevel_normal(hit.u, hit.v, bw);
    let ndotv = clamp(dot(n, v_dir), 0.04, 1.0);
    let ndotl = max(dot(n, l_dir), 0.0);
    let h_dir = safe_normalize(l_dir + v_dir, vec3<f32>(0.0, 1.0, 0.0));
    let ndoth = max(dot(n, h_dir), 0.0);

    let edge = min(min(hit.u, 1.0 - hit.u), min(hit.v, 1.0 - hit.v));
    let is_well = smoothstep_manual(0.115, 0.145, edge);
    let bevel_rim = 1.0 - smoothstep_manual(0.0, bw, edge);

    // Card art motif inside the recessed well.
    let cx = (hit.u - 0.5) * 2.0;
    let cy = (hit.v - 0.5) * 2.0;
    let rad = sqrt(cx * cx + cy * cy);
    let sigil = smoothstep_manual(0.36, 0.28, abs(rad - 0.42)) * 0.65
        + smoothstep_manual(0.18, 0.04, rad) * 0.85;

    var base_art = vec3<f32>(0.18, 0.24, 0.38);
    var frame_col = vec3<f32>(0.22, 0.20, 0.19);
    var foil_amt = 0.0;
    var metallic = 0.12;
    if (hit.surface_id == 2u) {
        base_art = mix(vec3<f32>(0.16, 0.26, 0.34), vec3<f32>(0.68, 0.72, 0.76), sigil);
        frame_col = vec3<f32>(0.20, 0.22, 0.25);
        foil_amt = 0.12 * uniforms.foil_intensity;
        metallic = 0.18;
    } else if (hit.surface_id == 3u) {
        base_art = mix(vec3<f32>(0.14, 0.16, 0.32), vec3<f32>(0.85, 0.82, 0.96), sigil);
        frame_col = vec3<f32>(0.36, 0.32, 0.46);
        foil_amt = 1.0 * uniforms.foil_intensity;
        metallic = 0.72;
    } else {
        base_art = mix(vec3<f32>(0.28, 0.18, 0.12), vec3<f32>(0.96, 0.78, 0.36), sigil);
        frame_col = vec3<f32>(0.78, 0.60, 0.26);
        foil_amt = 0.68 * uniforms.foil_intensity;
        metallic = 0.84;
    }

    let grating = sin(hit.u * 140.0 + hit.v * 96.0);
    let foil_phase = uniforms.hue_shift + ndotv * 1.45 + dot(vec3<f32>(1.0, 0.0, 0.0), h_dir) * 0.75 + grating * 0.07;
    let rainbow = spectral_iridescence(foil_phase);
    let foil_tint = select(rainbow, mix(vec3<f32>(0.95, 0.74, 0.32), rainbow, 0.38), hit.surface_id == 4u);

    let albedo = mix(frame_col, base_art, is_well);
    let atten = 12.0 / max(l_dist * l_dist, 1.0);
    let light_col = vec3<f32>(1.35, 1.28, 1.18) * atten;

    let diffuse = albedo * (1.0 - metallic * 0.55) * ndotl * light_col * 0.42;
    let rough = clamp(uniforms.coat_roughness, 0.06, 0.95);
    let f0_base = mix(vec3<f32>(0.04), foil_tint, clamp(foil_amt, 0.0, 1.0));
    let fres = schlick_fresnel_vec3(ndotv, f0_base);
    let spec = fres * ggx_d(ndoth, rough) * ndotl * light_col * 0.16;

    let bevel_glint = mix(vec3<f32>(0.85, 0.88, 0.95), foil_tint, 0.65)
        * bevel_rim
        * (0.18 + 0.62 * ndotl)
        * (0.5 + 0.5 * clamp(foil_amt, 0.0, 1.5));

    let sheen = foil_tint * clamp(foil_amt, 0.0, 1.5) * (0.15 + 0.45 * is_well) * (0.28 + 0.72 * ndotv);
    return clamp_rgb_finite(diffuse + spec + bevel_glint * 0.38 + sheen * 0.28);
}

fn coat_f0_from_ior(ior: f32) -> f32 {
    let n = clamp(ior, 1.01, 2.5);
    let r = (n - 1.0) / (n + 1.0);
    return clamp(r * r, 0.01, 0.25);
}

@compute @workgroup_size(8, 8, 1)
fn cs_tabletop_card_pathtrace(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = max(uniforms.width, 1u);
    let h = max(uniforms.height, 1u);
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let idx = gid.y * w + gid.x;
    let spp = clamp(uniforms.samples_per_pixel, 1u, 16u);
    let max_b = clamp(uniforms.max_bounces, 1u, 4u);
    let coat_f0 = coat_f0_from_ior(uniforms.coat_ior);

    let cam_pos = vec3<f32>(0.0, 2.55, 3.15);
    let cam_target = vec3<f32>(0.0, 0.08, 0.02);
    let forward = safe_normalize(cam_target - cam_pos, vec3<f32>(0.0, -0.6, -0.8));
    let right = safe_normalize(cross(forward, vec3<f32>(0.0, 1.0, 0.0)), vec3<f32>(1.0, 0.0, 0.0));
    let up = safe_normalize(cross(right, forward), vec3<f32>(0.0, 1.0, 0.0));
    let aspect = f32(w) / f32(h);

    var accum = vec3<f32>(0.0);
    var foil_metric = 0.0;

    for (var s: u32 = 0u; s < spp; s = s + 1u) {
        let base_seed = uniforms.seed ^ (gid.x * 1973u) ^ (gid.y * 9277u) ^ (s * 26699u);
        let jx = rand01(base_seed + 1u) - 0.5;
        let jy = rand01(base_seed + 7u) - 0.5;
        let sx = ((f32(gid.x) + 0.5 + jx * 0.85) / f32(w)) * 2.0 - 1.0;
        let sy = 1.0 - ((f32(gid.y) + 0.5 + jy * 0.85) / f32(h)) * 2.0;

        let rd = safe_normalize(
            forward * 1.48 + right * (sx * aspect * 0.88) + up * (sy * 0.88),
            forward,
        );
        let hit = trace_scene(cam_pos, rd);

        if (hit.hit == 0u) {
            accum = accum + eval_sky_and_area_light(rd);
            continue;
        }

        // Soft area light jitter sample.
        let lx_j = (rand01(base_seed + 13u) - 0.5) * 2.0 * clamp(uniforms.area_light_radius, 0.05, 1.5);
        let lz_j = (rand01(base_seed + 19u) - 0.5) * 2.0 * clamp(uniforms.area_light_radius, 0.05, 1.5);
        let light_pos = vec3<f32>(
            uniforms.area_light_x + lx_j,
            max(uniforms.area_light_y, 0.6),
            uniforms.area_light_z + lz_j,
        );
        let hit_pos = vec3<f32>(hit.px, hit.py, hit.pz);
        let to_l = light_pos - hit_pos;
        let l_dist = max(sqrt(dot(to_l, to_l)), 0.05);
        let l_dir = to_l * (1.0 / l_dist);
        let v_dir = safe_normalize(-rd, vec3<f32>(0.0, 1.0, 0.0));

        // Shadow ray test against elevated cards.
        let shadow_ro = hit_pos + vec3<f32>(0.0, 0.008, 0.0);
        let shadow_hit = trace_scene(shadow_ro, l_dir);
        let occluded = (shadow_hit.hit != 0u) && (shadow_hit.t < l_dist - 0.02);
        let vis = select(1.0, 0.24, occluded);

        if (hit.surface_id == 1u) {
            let albedo = eval_table_albedo(hit.px, hit.pz);
            let ndotl = max(l_dir.y, 0.0);
            let atten = 11.0 / max(l_dist * l_dist, 1.0);
            let direct = albedo * (0.14 + 0.86 * ndotl * atten * vis) * vec3<f32>(1.15, 1.10, 1.05);
            let bounce_env = eval_sky_and_area_light(vec3<f32>(rd.x, abs(rd.y) + 0.15, rd.z)) * albedo * 0.28;
            accum = accum + clamp_rgb_finite(direct + bounce_env);
        } else {
            foil_metric = foil_metric + select(0.25, 1.0, hit.surface_id >= 3u);
            let direct = shade_card_surface(hit, v_dir, l_dir, l_dist) * (0.22 + 0.78 * vis);

            // Fresnel dielectric clearcoat bounce pass.
            var coat_bounce = vec3<f32>(0.0);
            if (max_b >= 2u) {
                let n = card_bevel_normal(hit.u, hit.v, uniforms.bevel_width);
                let ndotv = clamp(dot(n, v_dir), 0.04, 1.0);
                let f_coat = schlick_fresnel_scalar(ndotv, coat_f0);
                let rough = clamp(uniforms.coat_roughness, 0.05, 0.95);
                let r_jx = (rand01(base_seed + 29u) - 0.5) * rough * 0.32;
                let r_jz = (rand01(base_seed + 37u) - 0.5) * rough * 0.32;
                let refl_dir = safe_normalize(reflect(rd, n) + vec3<f32>(r_jx, 0.0, r_jz), vec3<f32>(0.0, 1.0, 0.0));
                let b_hit = trace_scene(hit_pos + n * 0.012, refl_dir);
                var b_rad = vec3<f32>(0.0);
                if (b_hit.hit == 0u) {
                    b_rad = eval_sky_and_area_light(refl_dir);
                } else if (b_hit.surface_id == 1u) {
                    b_rad = eval_table_albedo(b_hit.px, b_hit.pz) * 0.9;
                } else {
                    b_rad = shade_card_surface(b_hit, -refl_dir, l_dir, l_dist) * 0.75;
                }
                coat_bounce = b_rad * (f_coat * 1.45 + 0.08);
            }
            accum = accum + clamp_rgb_finite(direct + coat_bounce);
        }
    }

    let inv_spp = 1.0 / f32(spp);
    let hdr = clamp_rgb_finite(accum * inv_spp * max(uniforms.exposure, 0.05));
    let mapped = hdr / (hdr + vec3<f32>(1.0));
    let sr = linear_to_srgb_ch(mapped.x);
    let sg = linear_to_srgb_ch(mapped.y);
    let sb = linear_to_srgb_ch(mapped.z);

    out_rgba[idx] = pack_rgba8(sr, sg, sb, 1.0);
    out_hdr[idx] = vec4<f32>(hdr.x, hdr.y, hdr.z, clamp(foil_metric * inv_spp, 0.0, 1.0));
}
