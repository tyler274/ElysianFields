// Anisotropic micro-mesh fishnet and sheer denier Fresnel transmission,
// subsurface sheen, thread diffraction lobe, and alpha-masked specular rule
// compute shader.
// Strictly core WGSL (no optional extensions) for portable naga 30.0.2 compilation.

struct HosieryOpticsIIUniforms {
    width: u32,                   // offset 0
    height: u32,                  // offset 4
    denier_min: f32,              // offset 8
    denier_max: f32,              // offset 12
    anisotropic_ratio: f32,       // offset 16
    moire_filter_strength: f32,   // offset 20
    fresnel_f0: f32,              // offset 24
    alpha_cutoff: f32,            // offset 28
    lattice_pitch_mm: f32,        // offset 32
    cord_radius_mm: f32,          // offset 36
    subsurface_strength: f32,     // offset 40
    diffraction_strength: f32,    // offset 44
    light_x: f32,                 // offset 48
    light_y: f32,                 // offset 52
    light_z: f32,                 // offset 56
    exposure: f32,                // offset 60
};

@group(0) @binding(0)
var<uniform> uniforms: HosieryOpticsIIUniforms;

@group(0) @binding(1)
var<storage, read_write> out_rgba: array<u32>;

@group(0) @binding(2)
var<storage, read_write> out_hdr: array<vec4<f32>>;

fn safe_finite(x: f32, fallback: f32) -> f32 {
    let ok = (x == x) && (abs(x) < 1.0e12);
    return select(fallback, x, ok);
}

fn clamp_rgb_finite(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        clamp(safe_finite(c.x, 0.0), 0.0, 16.0),
        clamp(safe_finite(c.y, 0.0), 0.0, 16.0),
        clamp(safe_finite(c.z, 0.0), 0.0, 16.0),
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

fn spectral_diffraction(phase: f32) -> vec3<f32> {
    let tau = 6.2831853;
    let rgb = 0.5 + 0.5 * cos(tau * (phase + vec3<f32>(0.0, 0.3333333, 0.6666667)));
    return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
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

@compute @workgroup_size(8, 8, 1)
fn cs_hosiery_fishnet_optics_ii(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = max(uniforms.width, 1u);
    let h = max(uniforms.height, 1u);
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let idx = gid.y * w + gid.x;

    let u = (f32(gid.x) + 0.5) / f32(w);
    let v = (f32(gid.y) + 0.5) / f32(h);

    // Denier sweep across X axis (sheer low-denier -> dense high-denier).
    let denier = mix(
        max(uniforms.denier_min, 5.0),
        max(uniforms.denier_max, max(uniforms.denier_min, 5.0)),
        u,
    );

    // Band selector across Y axis:
    // 0: sheer nylon Fresnel transmission + subsurface sheen
    // 1: diamond micro-mesh fishnet + alpha-masked specular rule
    // 2: lace micro-mesh with thread diffraction lobe + anisotropic sheen
    // 3: gradient sheer-to-fishnet cuff transition
    let band = min(u32(floor(v * 4.0)), 3u);
    let band_v = (v * 4.0) - floor(v * 4.0);

    // Curved cylindrical normal across the swatch so grazing Fresnel is clearly visible.
    let cyl_x = (band_v - 0.5) * 1.85;
    let cyl_y = (u - 0.5) * 0.45;
    let nz = sqrt(max(1.0 - min(cyl_x * cyl_x * 0.55 + cyl_y * cyl_y * 0.25, 0.92), 0.08));
    let base_n = safe_normalize(vec3<f32>(cyl_y * 0.65, cyl_x * 0.85, nz), vec3<f32>(0.0, 0.0, 1.0));
    let tangent = safe_normalize(vec3<f32>(1.0, 0.0, -base_n.x / max(base_n.z, 0.2)), vec3<f32>(1.0, 0.0, 0.0));
    let bitangent = safe_normalize(cross(base_n, tangent), vec3<f32>(0.0, 1.0, 0.0));

    let v_dir = vec3<f32>(0.0, 0.0, 1.0);
    let l_dir = safe_normalize(
        vec3<f32>(uniforms.light_x, uniforms.light_y, uniforms.light_z),
        vec3<f32>(0.35, 0.45, 0.82),
    );
    let h_dir = safe_normalize(l_dir + v_dir, vec3<f32>(0.0, 0.0, 1.0));

    // Analytic diamond fishnet coordinates (mm scale).
    let pitch = max(uniforms.lattice_pitch_mm, 0.25);
    let radius = clamp(uniforms.cord_radius_mm, 0.03, 0.44 * pitch);
    let uv_mm = vec2<f32>(u * 38.0, band_v * 14.0);
    let inv_sqrt2 = 0.70710678;
    let p = (uv_mm.x + uv_mm.y) * inv_sqrt2;
    let q = (uv_mm.x - uv_mm.y) * inv_sqrt2;
    let dp = lattice_dist(p, pitch);
    let dq = lattice_dist(q, pitch);
    let dist_cord = min(dp, dq) - radius;

    // Anti-moiré band limiting without derivative instructions (compute-safe).
    let pixel_fw = (38.0 / f32(w)) * (1.0 + clamp(uniforms.moire_filter_strength, 0.0, 1.0) * 1.5);
    let half_aa = max(0.5 * pixel_fw, 0.015);
    var mesh_cov = 1.0 - smoothstep_manual(-half_aa, half_aa, dist_cord);
    let cord_frac = clamp((2.0 * radius) / pitch, 0.0, 1.0);
    let mean_cov = clamp(2.0 * cord_frac - cord_frac * cord_frac, 0.0, 1.0);
    let nyquist_blend = smoothstep_manual(0.28 * pitch, 1.15 * pitch, pixel_fw);
    mesh_cov = clamp(mix(mesh_cov, mean_cov, nyquist_blend * clamp(uniforms.moire_filter_strength, 0.0, 1.0)), 0.0, 1.0);

    // Knot bulge perturbation at cord intersections.
    let knot_dist = sqrt(dp * dp + dq * dq);
    let knot_bulge = (1.0 - smoothstep_manual(0.0, max(radius * 2.4, 0.16), knot_dist))
        * (1.0 - nyquist_blend);

    // Coverage & weave modulation per band.
    var coverage = 1.0;
    var active_bulge = 0.0;
    if (band == 0u) {
        coverage = 1.0;
    } else if (band == 1u) {
        coverage = mesh_cov;
        active_bulge = knot_bulge;
    } else if (band == 2u) {
        let scallop = 0.52 + 0.48 * cos(p * 3.1415926 / pitch) * cos(q * 3.1415926 / pitch);
        coverage = clamp(mesh_cov * 0.78 + scallop * 0.32, 0.0, 1.0);
        active_bulge = knot_bulge * 0.85;
    } else {
        let cuff = smoothstep_manual(0.18, 0.82, band_v);
        coverage = mix(mesh_cov, 1.0, cuff);
        active_bulge = knot_bulge * (1.0 - cuff);
    }

    let n = safe_normalize(base_n + tangent * (active_bulge * 0.22) + bitangent * (active_bulge * 0.18), base_n);
    let ndotv = clamp(abs(dot(n, v_dir)), 0.04, 1.0);
    let ndotl = max(dot(n, l_dir), 0.0);

    // Alpha-masked specular rule: perforations below cutoff disable fabric specular lobe.
    let spec_mask = select(0.0, 1.0, coverage >= clamp(uniforms.alpha_cutoff, 0.05, 0.95));

    // Denier-coupled Beer-Lambert Fresnel transmission over subsurface skin.
    let sigma = denier * 0.017;
    let optical_path = 1.0 / max(ndotv, 0.08);
    let transmittance = clamp(exp(-sigma * optical_path), 0.0, 1.0);
    let fiber_opacity = clamp((1.0 - transmittance) * coverage, 0.0, 1.0);

    let f0 = clamp(uniforms.fresnel_f0, 0.01, 0.16);
    let fresnel = f0 + (1.0 - f0) * pow(clamp(1.0 - ndotv, 0.0, 1.0), 5.0);

    // Subsurface warm skin undertone + wrap diffuse sheen.
    let wrap_nl = clamp((dot(n, l_dir) + 0.45) / 1.45, 0.0, 1.0);
    let sss_term = pow(clamp(1.0 - ndotv, 0.0, 1.0), 2.2) * clamp(uniforms.subsurface_strength, 0.0, 1.5);
    let skin_base = vec3<f32>(0.84, 0.61, 0.50);
    let skin_lit = skin_base * (0.26 + 0.74 * wrap_nl)
        + vec3<f32>(0.92, 0.42, 0.32) * (sss_term * 0.24 * (1.0 - 0.55 * fiber_opacity));

    // Anisotropic microcylinder sheen (tangent-aligned Kajiya-Kay-style lobe).
    let t_dot_h = clamp(dot(tangent, h_dir), -1.0, 1.0);
    let sin_th = sqrt(max(1.0 - t_dot_h * t_dot_h, 0.0));
    let aniso_exp = 1.8 + 6.5 * clamp(uniforms.anisotropic_ratio, 0.0, 1.0);
    let aniso_sheen = pow(max(sin_th, 0.0001), aniso_exp) * (0.25 + 1.45 * fresnel) * spec_mask;

    // Thread diffraction iridescence lobe (strongest on band 2 lace micro-mesh & grazing edge).
    let diff_phase = dot(tangent, h_dir) * 1.9 + ndotv * 0.85 + p * 0.04;
    let diff_scale = select(0.28, 1.0, band == 2u) * clamp(uniforms.diffraction_strength, 0.0, 1.5);
    let diffraction_rgb = spectral_diffraction(diff_phase) * (aniso_sheen * diff_scale * 0.55);

    let fabric_tint = select(
        vec3<f32>(0.09, 0.08, 0.11),
        vec3<f32>(0.14, 0.10, 0.16),
        band == 2u,
    );
    let fabric_ao = clamp(1.0 - 0.24 * active_bulge, 0.5, 1.0);
    let fabric_lit = fabric_tint * (0.22 + 0.78 * ndotl) * fabric_ao
        + vec3<f32>(0.88, 0.86, 0.92) * (aniso_sheen * 0.48)
        + diffraction_rgb;

    let blend_w = clamp(fiber_opacity + fresnel * coverage * 0.22, 0.0, 1.0);
    let seam_line = smoothstep_manual(0.03, 0.0, min(band_v, 1.0 - band_v));
    var hdr = mix(skin_lit, fabric_lit, blend_w);
    hdr = mix(hdr, vec3<f32>(0.03, 0.03, 0.04), seam_line * 0.75);
    hdr = clamp_rgb_finite(hdr * max(uniforms.exposure, 0.05));

    let mapped = hdr / (hdr + vec3<f32>(1.0));
    let sr = linear_to_srgb_ch(mapped.x);
    let sg = linear_to_srgb_ch(mapped.y);
    let sb = linear_to_srgb_ch(mapped.z);

    out_rgba[idx] = pack_rgba8(sr, sg, sb, 1.0);
    out_hdr[idx] = vec4<f32>(hdr.x, hdr.y, hdr.z, spec_mask);
}
