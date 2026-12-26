// Scene 11: Volumetric Fresnel/scanline holographic summon silhouette +
// dual-layer sheer silk/fishnet hosiery anisotropy + iridescent card-foil specular lobe.
// Strictly core WGSL (zero optional extensions) for portable naga 30.0.2 compilation.

struct HoloSummonUniforms {
    width: u32,                // offset 0
    height: u32,               // offset 4
    march_steps: u32,          // offset 8
    seed: u32,                 // offset 12
    holo_intensity: f32,       // offset 16
    scanline_freq: f32,        // offset 20
    scanline_strength: f32,    // offset 24
    phase_time: f32,           // offset 28
    denier_sheer: f32,         // offset 32
    anisotropic_ratio: f32,    // offset 36
    alpha_cutoff: f32,         // offset 40
    moire_filter: f32,         // offset 44
    foil_intensity: f32,       // offset 48
    coat_roughness: f32,       // offset 52
    hue_shift: f32,            // offset 56
    exposure: f32,             // offset 60
};

@group(0) @binding(0)
var<uniform> uniforms: HoloSummonUniforms;

@group(0) @binding(1)
var<storage, read_write> out_rgba: array<u32>;

@group(0) @binding(2)
var<storage, read_write> out_hdr: array<vec4<f32>>;

const FLAG_HOLO_SILHOUETTE: u32 = 1u;
const FLAG_HOSIERY_SPEC_ACTIVE: u32 = 2u;
const FLAG_HOSIERY_SPEC_MASKED: u32 = 4u;
const FLAG_FOIL_CARD: u32 = 8u;

fn safe_finite(x: f32, fallback: f32) -> f32 {
    let ok = (x == x) && (abs(x) < 1.0e12);
    return select(fallback, x, ok);
}

fn clamp_rgb_finite(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        clamp(safe_finite(c.x, 0.0), 0.0, 64.0),
        clamp(safe_finite(c.y, 0.0), 0.0, 64.0),
        clamp(safe_finite(c.z, 0.0), 0.0, 64.0),
    );
}

fn safe_normalize(v: vec3<f32>, fallback: vec3<f32>) -> vec3<f32> {
    let len2 = dot(v, v);
    if (len2 > 1.0e-12) {
        return v * (1.0 / sqrt(len2));
    }
    return fallback;
}

fn smoothstep_manual(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = max(edge1 - edge0, 1.0e-5);
    let t = clamp((x - edge0) / span, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn lattice_dist(coord: f32, period: f32) -> f32 {
    let safe_p = max(period, 0.05);
    let frac = coord / safe_p - floor(coord / safe_p);
    return min(frac, 1.0 - frac) * safe_p;
}

fn spectral_iridescence(phase: f32) -> vec3<f32> {
    let tau = 6.2831853;
    let rgb = 0.5 + 0.5 * cos(tau * (phase + vec3<f32>(0.0, 0.3333333, 0.6666667)));
    return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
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

fn ggx_d(ndoth: f32, roughness: f32) -> f32 {
    let a = max(roughness * roughness, 0.02);
    let a2 = a * a;
    let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    return a2 / max(3.14159265 * d * d, 0.0002);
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

fn card_bevel_normal(u: f32, v: f32, bevel_w: f32) -> vec3<f32> {
    let bw = clamp(bevel_w, 0.02, 0.18);
    let edge_u = min(u, 1.0 - u);
    let edge_v = min(v, 1.0 - v);
    let edge = min(edge_u, edge_v);
    let outer_bevel = 1.0 - smoothstep_manual(0.0, bw, edge);
    let inner_dist = abs(edge - 0.12);
    let inner_bevel = 1.0 - smoothstep_manual(0.0, bw * 0.55, inner_dist);
    let sx = select(-1.0, 1.0, u < 0.5);
    let sz = select(-1.0, 1.0, v < 0.5);
    let tilt = outer_bevel * 0.40 + inner_bevel * 0.22;
    let nx = select(0.0, sx * tilt, edge_u <= edge_v);
    let nz = select(0.0, sz * tilt, edge_v < edge_u);
    return safe_normalize(vec3<f32>(nx, 1.0, nz), vec3<f32>(0.0, 1.0, 0.0));
}

fn eval_backdrop(rd: vec3<f32>, hue_shift: f32) -> vec3<f32> {
    let up = clamp(rd.y * 0.5 + 0.5, 0.0, 1.0);
    let low = vec3<f32>(0.03, 0.04, 0.09);
    let high = vec3<f32>(0.09, 0.08, 0.18);
    let base = mix(low, high, up * up);
    let glow_dir = safe_normalize(vec3<f32>(0.0, 0.35, -1.0), vec3<f32>(0.0, 0.0, -1.0));
    let halo = pow(max(dot(rd, glow_dir), 0.0), 6.0);
    let tint = mix(vec3<f32>(0.10, 0.28, 0.48), spectral_iridescence(hue_shift + 0.55), 0.35);
    return clamp_rgb_finite(base + tint * halo * 0.35);
}

struct HitCyl {
    hit: u32,
    t: f32,
    side: f32,
    px: f32,
    py: f32,
    pz: f32,
    nx: f32,
    ny: f32,
    nz: f32,
};

fn test_hosiery_cylinder(
    ro: vec3<f32>,
    rd: vec3<f32>,
    cx: f32,
    cz: f32,
    radius: f32,
    y_min: f32,
    y_max: f32,
    side: f32,
    best_in: HitCyl,
) -> HitCyl {
    var best = best_in;
    let ox = ro.x - cx;
    let oz = ro.z - cz;
    let a = rd.x * rd.x + rd.z * rd.z;
    if (a < 1.0e-6) {
        return best;
    }
    let b = 2.0 * (ox * rd.x + oz * rd.z);
    let c = ox * ox + oz * oz - radius * radius;
    let disc = b * b - 4.0 * a * c;
    if (disc < 0.0) {
        return best;
    }
    let sdisc = sqrt(max(disc, 0.0));
    let t0 = (-b - sdisc) / (2.0 * a);
    if (t0 > 0.001 && t0 < best.t) {
        let p = ro + rd * t0;
        if (p.y >= y_min && p.y <= y_max) {
            let n = safe_normalize(vec3<f32>(p.x - cx, 0.08 * (p.y - 0.55), p.z - cz), vec3<f32>(0.0, 0.0, 1.0));
            best.hit = 1u;
            best.t = t0;
            best.side = side;
            best.px = p.x;
            best.py = p.y;
            best.pz = p.z;
            best.nx = n.x;
            best.ny = n.y;
            best.nz = n.z;
        }
    }
    return best;
}

fn holo_silhouette_density(p: vec3<f32>) -> f32 {
    let ax = abs(p.x);
    let y = p.y;
    let z = p.z;

    // Rising summon beam from the foil card face.
    let beam_r = mix(0.92, 0.52, clamp((y - 0.08) / 0.85, 0.0, 1.0));
    let radial = sqrt(p.x * p.x + p.z * p.z);
    let beam_ring = (1.0 - smoothstep_manual(0.0, 0.14, abs(radial - beam_r)))
        * (1.0 - smoothstep_manual(0.10, 1.05, y))
        * smoothstep_manual(0.04, 0.14, y);

    // Sculpted torso and flared spectral mantle.
    let torso_r = 0.28 + 0.14 * (1.0 - smoothstep_manual(0.85, 1.55, y));
    let torso_d = sqrt(p.x * p.x + z * z * 1.45) - torso_r;
    let torso = (1.0 - smoothstep_manual(-0.08, 0.16, torso_d))
        * smoothstep_manual(0.75, 0.92, y)
        * (1.0 - smoothstep_manual(1.48, 1.66, y));

    // Crowned head orb.
    let hd_dx = p.x;
    let hd_dy = y - 1.72;
    let hd_dz = z;
    let head_d = sqrt(hd_dx * hd_dx + hd_dy * hd_dy + hd_dz * hd_dz) - 0.18;
    let head = 1.0 - smoothstep_manual(-0.04, 0.10, head_d);

    // Twin swept holographic wings.
    let wing_y_center = 1.38 + 0.42 * sin(clamp((ax - 0.18) * 1.85, 0.0, 1.57));
    let wing_half_h = max(0.32 - ax * 0.20, 0.06);
    let wing = (1.0 - smoothstep_manual(0.0, wing_half_h, abs(y - wing_y_center)))
        * (1.0 - smoothstep_manual(0.0, 0.15, abs(z + ax * 0.18)))
        * smoothstep_manual(0.16, 0.28, ax)
        * (1.0 - smoothstep_manual(0.92, 1.12, ax));

    return clamp(beam_ring * 0.72 + torso * 0.95 + head * 1.05 + wing * 0.85, 0.0, 1.5);
}

fn eval_foil_card_pedestal(
    ro: vec3<f32>,
    rd: vec3<f32>,
    l_dir: vec3<f32>,
    v_dir: vec3<f32>,
) -> vec4<f32> {
    if (abs(rd.y) < 1.0e-6) {
        return vec4<f32>(0.0, 0.0, 0.0, -1.0);
    }
    let card_h = 0.08;
    let t = (card_h - ro.y) / rd.y;
    if (t <= 0.001 || t > 40.0) {
        return vec4<f32>(0.0, 0.0, 0.0, -1.0);
    }
    let p = ro + rd * t;
    let half_w = 1.06;
    let half_d = 1.36;
    if (abs(p.x) > half_w || abs(p.z) > half_d) {
        return vec4<f32>(0.0, 0.0, 0.0, -1.0);
    }

    let u = clamp((p.x / half_w) * 0.5 + 0.5, 0.0, 1.0);
    let v = clamp((p.z / half_d) * 0.5 + 0.5, 0.0, 1.0);
    let n = card_bevel_normal(u, v, 0.08);
    let ndotv = clamp(dot(n, v_dir), 0.04, 1.0);
    let ndotl = max(dot(n, l_dir), 0.0);
    let h_dir = safe_normalize(l_dir + v_dir, vec3<f32>(0.0, 1.0, 0.0));
    let ndoth = max(dot(n, h_dir), 0.0);

    let edge = min(min(u, 1.0 - u), min(v, 1.0 - v));
    let is_well = smoothstep_manual(0.11, 0.145, edge);
    let bevel_rim = 1.0 - smoothstep_manual(0.0, 0.085, edge);

    let rad = sqrt(p.x * p.x + p.z * p.z);
    let sigil_ring = 1.0 - smoothstep_manual(0.0, 0.065, abs(rad - 0.68));
    let sigil_inner = 1.0 - smoothstep_manual(0.0, 0.045, abs(rad - 0.36));
    let sigil = clamp(sigil_ring + sigil_inner * 0.85, 0.0, 1.0);

    let grating = sin(u * 136.0 + v * 92.0);
    let foil_phase = uniforms.hue_shift + ndotv * 1.55 + h_dir.x * 0.80 + grating * 0.08;
    let rainbow = spectral_iridescence(foil_phase);

    let base_art = mix(vec3<f32>(0.09, 0.12, 0.24), vec3<f32>(0.36, 0.82, 0.98), sigil * 0.85);
    let frame_col = mix(vec3<f32>(0.28, 0.24, 0.38), vec3<f32>(0.88, 0.72, 0.38), 0.42);
    let albedo = mix(frame_col, base_art, is_well);

    let f0 = mix(vec3<f32>(0.05), rainbow, clamp(uniforms.foil_intensity * 0.72, 0.0, 1.0));
    let fres = schlick_fresnel_vec3(ndotv, f0);
    let rough = clamp(uniforms.coat_roughness, 0.06, 0.95);
    let spec = fres * (ggx_d(ndoth, rough) * ndotl * 0.26);

    let diffuse = albedo * (0.20 + 0.72 * ndotl);
    let sheen = rainbow * clamp(uniforms.foil_intensity, 0.0, 2.0) * (0.14 + 0.34 * is_well) * (0.25 + 0.75 * ndotv);
    let bevel_glint = mix(vec3<f32>(0.90, 0.94, 1.0), rainbow, 0.65) * bevel_rim * (0.28 + 0.65 * ndotl);
    let rune_emit = vec3<f32>(0.22, 0.86, 1.0) * sigil * 0.75 * clamp(uniforms.holo_intensity, 0.0, 2.0);

    let col = clamp_rgb_finite(diffuse + spec + sheen * 0.32 + bevel_glint * 0.40 + rune_emit);
    return vec4<f32>(col, t);
}

fn shade_dual_layer_hosiery(
    hit: HitCyl,
    l_dir: vec3<f32>,
    v_dir: vec3<f32>,
    w: u32,
) -> vec4<f32> {
    let base_n = safe_normalize(vec3<f32>(hit.nx, hit.ny, hit.nz), vec3<f32>(0.0, 0.0, 1.0));
    let tangent = safe_normalize(
        vec3<f32>(0.0, 1.0, -base_n.y / max(abs(base_n.z), 0.25)),
        vec3<f32>(0.0, 1.0, 0.0),
    );
    let bitangent = safe_normalize(cross(base_n, tangent), vec3<f32>(1.0, 0.0, 0.0));
    let h_dir = safe_normalize(l_dir + v_dir, vec3<f32>(0.0, 0.0, 1.0));

    let phi = atan2(base_n.x, base_n.z);
    let u_tex = (phi / 6.2831853 + 0.5) * 20.0 + hit.side * 3.0;
    let v_tex = (hit.py - 0.08) * 16.0;

    let inv_sqrt2 = 0.70710678;
    let p = (u_tex + v_tex) * inv_sqrt2;
    let q = (u_tex - v_tex) * inv_sqrt2;
    let pitch = 1.65;
    let cord_radius = 0.24;
    let dp = lattice_dist(p, pitch);
    let dq = lattice_dist(q, pitch);
    let dist_cord = min(dp, dq) - cord_radius;

    let moire = clamp(uniforms.moire_filter, 0.0, 1.0);
    let pixel_fw = (20.0 / f32(max(w, 1u))) * (1.0 + moire * 1.4);
    let half_aa = max(0.5 * pixel_fw, 0.015);
    var fishnet_cov = 1.0 - smoothstep_manual(-half_aa, half_aa, dist_cord);
    let cord_frac = clamp((2.0 * cord_radius) / pitch, 0.0, 1.0);
    let mean_cov = clamp(2.0 * cord_frac - cord_frac * cord_frac, 0.0, 1.0);
    let nyquist_blend = smoothstep_manual(0.28 * pitch, 1.15 * pitch, pixel_fw);
    fishnet_cov = clamp(fishnet_cov + (mean_cov - fishnet_cov) * (nyquist_blend * moire), 0.0, 1.0);

    let knot_dist = sqrt(dp * dp + dq * dq);
    let knot_bulge = (1.0 - smoothstep_manual(0.0, 0.55, knot_dist)) * (1.0 - nyquist_blend);
    let n = safe_normalize(base_n + tangent * (knot_bulge * 0.20) + bitangent * (knot_bulge * 0.16), base_n);

    let ndotv = clamp(abs(dot(n, v_dir)), 0.04, 1.0);
    let ndotl = max(dot(n, l_dir), 0.0);

    // Alpha-masked specular rule for outer fishnet layer.
    let spec_mask = select(0.0, 1.0, fishnet_cov >= clamp(uniforms.alpha_cutoff, 0.05, 0.95));

    // Layer 1: Inner sheer silk nylon Fresnel transmission + warm subsurface sheen.
    let denier = max(uniforms.denier_sheer, 5.0);
    let sigma = denier * 0.018;
    let optical_path = 1.0 / max(ndotv, 0.08);
    let silk_trans = clamp(exp(-sigma * optical_path), 0.0, 1.0);
    let silk_opacity = clamp(1.0 - silk_trans, 0.0, 1.0);
    let fresnel_silk = schlick_fresnel_scalar(ndotv, 0.045);

    let wrap_nl = clamp((dot(n, l_dir) + 0.45) / 1.45, 0.0, 1.0);
    let sss = pow(clamp(1.0 - ndotv, 0.0, 1.0), 2.1);
    let skin_lit = vec3<f32>(0.84, 0.62, 0.52) * (0.28 + 0.72 * wrap_nl)
        + vec3<f32>(0.95, 0.46, 0.36) * (sss * 0.24 * (1.0 - 0.5 * silk_opacity));

    let t_dot_h = clamp(dot(tangent, h_dir), -1.0, 1.0);
    let sin_th = sqrt(max(1.0 - t_dot_h * t_dot_h, 0.0));
    let aniso_exp = 2.0 + 6.0 * clamp(uniforms.anisotropic_ratio, 0.0, 1.0);
    let silk_sheen = pow(max(sin_th, 0.0001), aniso_exp * 0.75) * (0.22 + 1.15 * fresnel_silk);
    let layer1_col = mix(
        skin_lit,
        vec3<f32>(0.18, 0.17, 0.26) * (0.25 + 0.75 * ndotl) + vec3<f32>(0.68, 0.76, 0.96) * (silk_sheen * 0.36),
        clamp(silk_opacity + fresnel_silk * 0.28, 0.0, 1.0),
    );

    // Layer 2: Outer diamond fishnet micro-mesh with alpha-masked anisotropic specular & diffraction.
    let fishnet_sheen = pow(max(sin_th, 0.0001), aniso_exp) * (0.28 + 1.40 * fresnel_silk) * spec_mask;
    let diff_phase = uniforms.hue_shift + t_dot_h * 1.8 + ndotv * 0.8 + p * 0.05;
    let diffraction = spectral_iridescence(diff_phase) * (fishnet_sheen * 0.42);
    let fishnet_ao = clamp(1.0 - 0.25 * knot_bulge, 0.5, 1.0);
    let fishnet_col = vec3<f32>(0.08, 0.07, 0.12) * ((0.22 + 0.78 * ndotl) * fishnet_ao)
        + vec3<f32>(0.90, 0.88, 0.96) * (fishnet_sheen * 0.52)
        + diffraction;

    let layer_mix = clamp(fishnet_cov * (0.76 + 0.20 * fresnel_silk), 0.0, 1.0);
    let holo_rim = vec3<f32>(0.24, 0.88, 1.0) * pow(clamp(1.0 - ndotv, 0.0, 1.0), 3.0) * 0.55 * clamp(uniforms.holo_intensity, 0.0, 2.0);
    let final_col = clamp_rgb_finite(mix(layer1_col, fishnet_col, layer_mix) + holo_rim);
    return vec4<f32>(final_col, spec_mask);
}

@compute @workgroup_size(8, 8, 1)
fn cs_holo_summon_render(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = max(uniforms.width, 1u);
    let h = max(uniforms.height, 1u);
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let idx = gid.y * w + gid.x;

    let aspect = f32(w) / f32(h);
    let sx = ((f32(gid.x) + 0.5) / f32(w)) * 2.0 - 1.0;
    let sy = 1.0 - ((f32(gid.y) + 0.5) / f32(h)) * 2.0;

    let cam_pos = vec3<f32>(0.0, 1.28, 3.05);
    let cam_target = vec3<f32>(0.0, 0.82, 0.0);
    let forward = safe_normalize(cam_target - cam_pos, vec3<f32>(0.0, -0.15, -0.98));
    let right = safe_normalize(cross(forward, vec3<f32>(0.0, 1.0, 0.0)), vec3<f32>(1.0, 0.0, 0.0));
    let up = safe_normalize(cross(right, forward), vec3<f32>(0.0, 1.0, 0.0));
    let rd = safe_normalize(forward * 1.62 + right * (sx * aspect * 0.92) + up * (sy * 0.92), forward);
    let v_dir = safe_normalize(-rd, vec3<f32>(0.0, 0.0, 1.0));
    let l_dir = safe_normalize(vec3<f32>(0.42, 0.68, 0.60), vec3<f32>(0.4, 0.7, 0.6));

    var accum = eval_backdrop(rd, uniforms.hue_shift);
    var best_t = 40.0;
    var flags: u32 = 0u;

    // 1. Arena floor plane outside the pedestal.
    if (abs(rd.y) > 1.0e-6) {
        let t_floor = -cam_pos.y / rd.y;
        if (t_floor > 0.001 && t_floor < best_t) {
            let pf = cam_pos + rd * t_floor;
            if (abs(pf.x) < 16.0 && abs(pf.z) < 16.0) {
                let grid = abs(sin(pf.x * 3.14159265) * sin(pf.z * 3.14159265));
                let dist_fade = exp(-0.08 * (pf.x * pf.x + pf.z * pf.z));
                let floor_col = vec3<f32>(0.03, 0.05, 0.09) + vec3<f32>(0.06, 0.16, 0.28) * grid * dist_fade;
                accum = clamp_rgb_finite(floor_col);
                best_t = t_floor;
            }
        }
    }

    // 2. Iridescent foil card pedestal.
    let card_hit = eval_foil_card_pedestal(cam_pos, rd, l_dir, v_dir);
    if (card_hit.w > 0.0 && card_hit.w < best_t) {
        accum = card_hit.xyz;
        best_t = card_hit.w;
        flags = flags | FLAG_FOIL_CARD;
    }

    // 3. Dual-layer sheer silk / fishnet hosiery legs rising from pedestal.
    var h_hit = HitCyl(0u, best_t, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0);
    h_hit = test_hosiery_cylinder(cam_pos, rd, -0.26, 0.0, 0.19, 0.08, 0.96, -1.0, h_hit);
    h_hit = test_hosiery_cylinder(cam_pos, rd, 0.26, 0.0, 0.19, 0.08, 0.96, 1.0, h_hit);
    if (h_hit.hit != 0u) {
        let h_shaded = shade_dual_layer_hosiery(h_hit, l_dir, v_dir, w);
        accum = h_shaded.xyz;
        best_t = h_hit.t;
        if (h_shaded.w > 0.5) {
            flags = flags | FLAG_HOSIERY_SPEC_ACTIVE;
        } else {
            flags = flags | FLAG_HOSIERY_SPEC_MASKED;
        }
    }

    // 4. Volumetric Fresnel / scanline holographic summon silhouette raymarch.
    let steps = clamp(uniforms.march_steps, 4u, 48u);
    let t_start = 1.25;
    let t_end = min(best_t + 1.85, 4.95);
    let dt = max((t_end - t_start) / f32(steps), 0.01);
    var holo_trans = 1.0;
    var holo_glow = vec3<f32>(0.0, 0.0, 0.0);
    var holo_accum_d = 0.0;

    let scan_freq = max(uniforms.scanline_freq, 1.0);
    let scan_str = clamp(uniforms.scanline_strength, 0.0, 1.0);
    let holo_gain = clamp(uniforms.holo_intensity, 0.0, 2.5);

    for (var s: u32 = 0u; s < steps; s = s + 1u) {
        let t_curr = t_start + (f32(s) + 0.5) * dt;
        let p = cam_pos + rd * t_curr;
        if (p.y < 0.08 || p.y > 2.25 || abs(p.x) > 1.25 || abs(p.z) > 1.25) {
            continue;
        }
        let d = holo_silhouette_density(p);
        if (d > 0.01) {
            let eps = 0.04;
            let gx = holo_silhouette_density(p + vec3<f32>(eps, 0.0, 0.0)) - d;
            let gy = holo_silhouette_density(p + vec3<f32>(0.0, eps, 0.0)) - d;
            let gz = holo_silhouette_density(p + vec3<f32>(0.0, 0.0, eps)) - d;
            let gn = safe_normalize(vec3<f32>(-gx, -gy, -gz), vec3<f32>(0.0, 0.0, 1.0));
            let fres = pow(clamp(1.0 - abs(dot(gn, v_dir)), 0.0, 1.0), 2.2);

            let scan = 1.0 - scan_str * (0.5 + 0.5 * sin(p.y * scan_freq + uniforms.phase_time));
            let height_t = clamp((p.y - 0.10) / 1.95, 0.0, 1.0);
            let spec_col = mix(
                vec3<f32>(0.18, 0.85, 1.0),
                mix(vec3<f32>(0.68, 0.36, 1.0), spectral_iridescence(uniforms.hue_shift + height_t), 0.35),
                height_t,
            );

            // Slightly soften hologram over foreground solid geometry so hosiery stays legible.
            let depth_fade = select(0.32, 1.0, t_curr <= best_t + 0.05);
            let emit = spec_col * (d * (0.28 + 1.15 * fres) * scan * holo_gain * depth_fade);
            holo_glow = holo_glow + emit * (holo_trans * dt * 1.45);
            holo_trans = holo_trans * exp(-d * dt * 0.42 * depth_fade);
            holo_accum_d = holo_accum_d + d * dt;
        }
    }

    if (holo_accum_d > 0.08) {
        flags = flags | FLAG_HOLO_SILHOUETTE;
    }

    let hdr = clamp_rgb_finite((accum * (0.55 + 0.45 * holo_trans) + holo_glow) * max(uniforms.exposure, 0.05));
    let mapped = hdr / (hdr + vec3<f32>(1.0));
    let sr = linear_to_srgb_ch(mapped.x);
    let sg = linear_to_srgb_ch(mapped.y);
    let sb = linear_to_srgb_ch(mapped.z);

    out_rgba[idx] = pack_rgba8(sr, sg, sb, 1.0);
    out_hdr[idx] = vec4<f32>(hdr.x, hdr.y, hdr.z, f32(flags));
}
