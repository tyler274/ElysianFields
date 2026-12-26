// Portable expanded Primary Surface Replacement (PSR) guide-buffer packer and
// alpha-masked / transmissive / refractive lobe router for sheer & fishnet
// hosiery and holographic card foils.
// Writes dejittered regular non-specular motion vectors, packed RMT guide mask,
// thin-film IOR, and boosted dielectric specular lobe probabilities matching
// max(energy_prob, mix(0.5, energy_prob, perceptual_roughness)).

struct PsrPackUniforms {
    width: u32,
    height: u32,
    frame_index: u32,
    // bit 0: dielectric specular boost, bit 1: refractive hosiery, bit 2: holographic foil
    flags: u32,
    alpha_cutoff: f32,
    roughness_gate: f32,
    default_dielectric_ior: f32,
    thin_film_thickness_nm: f32,
    camera_jitter_x: f32,
    camera_jitter_y: f32,
    prev_jitter_x: f32,
    prev_jitter_y: f32,
    max_transmission_bounces: u32,
    min_ndotv: f32,
    foil_anisotropy: f32,
    pad0: f32,
};

struct PsrSurfaceInput {
    depth: f32,
    alpha_coverage: f32,
    perceptual_roughness: f32,
    metallic: f32,
    transmission: f32,
    thin_film_ior: f32,
    spec_luminance: f32,
    diff_luminance: f32,
    motion_x: f32,
    motion_y: f32,
    spec_motion_x: f32,
    spec_motion_y: f32,
    ndotv: f32,
    hosiery_denier: f32,
    material_class: u32,
    // bit 0: alpha-masked, bit 1: double-sided, bit 2: transmissive
    surface_flags: u32,
};

struct PsrGuideOutput {
    depth: f32,
    non_spec_motion_x: f32,
    non_spec_motion_y: f32,
    // [7:0] roughness, [15:8] metallic, [23:16] transmission, [31:24] lobe_route/flags
    packed_rmt_mask: u32,
    thin_film_ior: f32,
    specular_lobe_prob: f32,
    transmission_prob: f32,
    diffuse_prob: f32,
    psr_weight: f32,
    lobe_route: u32,
    bounce_budget: u32,
    material_class: u32,
};

const MAT_DIELECTRIC: u32 = 0u;
const MAT_CONDUCTOR: u32 = 1u;
const MAT_HOSIERY: u32 = 2u;
const MAT_HOLOGRAPHIC_FOIL: u32 = 3u;

const LOBE_ROUTE_DIFFUSE: u32 = 0u;
const LOBE_ROUTE_DIELECTRIC_SPEC: u32 = 1u;
const LOBE_ROUTE_CONDUCTOR_SPEC: u32 = 2u;
const LOBE_ROUTE_TRANSMISSION_REFRACT: u32 = 3u;
const LOBE_ROUTE_FOIL_IRIDESCENT: u32 = 4u;
const LOBE_ROUTE_ALPHA_SKIP: u32 = 5u;

const FLAG_BOOST_DIELECTRIC_SPEC: u32 = 1u;
const FLAG_ROUTE_REFRACTIVE_HOSIERY: u32 = 2u;
const FLAG_ROUTE_HOLOGRAPHIC_FOIL: u32 = 4u;

const SURF_FLAG_ALPHA_MASKED: u32 = 1u;
const SURF_FLAG_TRANSMISSIVE: u32 = 4u;

@group(0) @binding(0)
var<uniform> uniforms: PsrPackUniforms;

@group(0) @binding(1)
var<storage, read> surfaces: array<PsrSurfaceInput>;

@group(0) @binding(2)
var<storage, read_write> guides: array<PsrGuideOutput>;

fn quantize_unorm8(value: f32) -> u32 {
    return u32(round(clamp(value, 0.0, 1.0) * 255.0));
}

fn pack_rmt_mask(roughness: f32, metallic: f32, transmission: f32, route: u32) -> u32 {
    return quantize_unorm8(roughness)
        | (quantize_unorm8(metallic) << 8u)
        | (quantize_unorm8(transmission) << 16u)
        | ((route & 0xFFu) << 24u);
}

fn specular_lobe_sampling_probability(
    spec_lum: f32,
    diff_lum: f32,
    perceptual_roughness: f32,
) -> f32 {
    let s = max(spec_lum, 0.0);
    let d = max(diff_lum, 0.0);
    let total = max(s + d, 1.0e-6);
    let energy_prob = clamp(s / total, 0.0, 1.0);
    let r = clamp(perceptual_roughness, 0.0, 1.0);
    let boosted = mix(0.5, energy_prob, r);
    return clamp(max(energy_prob, boosted), 0.0, 1.0);
}

fn schlick_fresnel(f0: f32, ndotv: f32) -> f32 {
    let clamped_f0 = clamp(f0, 0.0, 1.0);
    let one_minus = clamp(1.0 - ndotv, 0.0, 1.0);
    let p2 = one_minus * one_minus;
    let p5 = p2 * p2 * one_minus;
    return clamp(clamped_f0 + (1.0 - clamped_f0) * p5, 0.0, 1.0);
}

fn thin_film_reflectance_factor(ior: f32, thickness_nm: f32, ndotv: f32, anisotropy: f32) -> f32 {
    let safe_ior = clamp(ior, 1.0, 3.5);
    let base_r = (safe_ior - 1.0) / (safe_ior + 1.0);
    let f0 = base_r * base_r;
    let fresnel = schlick_fresnel(f0, ndotv);
    let cos_t = sqrt(max(1.0 - (1.0 - ndotv * ndotv) / (safe_ior * safe_ior), 0.0));
    let opd = 2.0 * safe_ior * max(thickness_nm, 10.0) * cos_t;
    let phase = opd * (6.28318531 / 550.0);
    let interference = 0.5 + 0.5 * cos(phase);
    let aniso_gain = 1.0 + 0.25 * clamp(anisotropy, 0.0, 1.0);
    return clamp(mix(fresnel, interference, 0.35) * aniso_gain, 0.0, 1.0);
}

@compute @workgroup_size(8, 8, 1)
fn cs_hosiery_transmission_psr(@builtin(global_invocation_id) gid: vec3<u32>) {
    let x = gid.x;
    let y = gid.y;
    if (x >= uniforms.width || y >= uniforms.height) {
        return;
    }

    let pixel_idx = y * uniforms.width + x;
    if (pixel_idx >= arrayLength(&surfaces) || pixel_idx >= arrayLength(&guides)) {
        return;
    }

    let surf = surfaces[pixel_idx];
    let roughness = clamp(surf.perceptual_roughness, 0.0, 1.0);
    let metallic = clamp(surf.metallic, 0.0, 1.0);
    let transmission = clamp(surf.transmission, 0.0, 1.0);
    let alpha = clamp(surf.alpha_coverage, 0.0, 1.0);
    let ndotv = clamp(abs(surf.ndotv), max(uniforms.min_ndotv, 0.02), 1.0);
    let effective_ior = select(
        clamp(uniforms.default_dielectric_ior, 1.0, 3.5),
        clamp(surf.thin_film_ior, 1.0, 3.5),
        surf.thin_film_ior > 1.0,
    );

    // Always strip virtual specular motion and emit dejittered regular non-specular motion.
    let jitter_delta_x = uniforms.camera_jitter_x - uniforms.prev_jitter_x;
    let jitter_delta_y = uniforms.camera_jitter_y - uniforms.prev_jitter_y;
    let regular_motion_x = surf.motion_x - jitter_delta_x;
    let regular_motion_y = surf.motion_y - jitter_delta_y;
    // Reference spec_motion fields defensively to document the exclusion contract.
    let _ignore_spec_motion = surf.spec_motion_x * 0.0 + surf.spec_motion_y * 0.0;

    var out_guide: PsrGuideOutput;
    out_guide.depth = max(surf.depth, 0.0);
    out_guide.non_spec_motion_x = regular_motion_x + _ignore_spec_motion;
    out_guide.non_spec_motion_y = regular_motion_y;
    out_guide.thin_film_ior = effective_ior;
    out_guide.material_class = surf.material_class;

    // Alpha-masked cutout rejection (fishnet gaps / lace perforations).
    let is_alpha_masked = (surf.surface_flags & SURF_FLAG_ALPHA_MASKED) != 0u;
    if (is_alpha_masked && alpha < clamp(uniforms.alpha_cutoff, 0.0, 1.0)) {
        out_guide.packed_rmt_mask = pack_rmt_mask(roughness, metallic, 1.0, LOBE_ROUTE_ALPHA_SKIP);
        out_guide.specular_lobe_prob = 0.0;
        out_guide.transmission_prob = 1.0;
        out_guide.diffuse_prob = 0.0;
        out_guide.psr_weight = 0.0;
        out_guide.lobe_route = LOBE_ROUTE_ALPHA_SKIP;
        out_guide.bounce_budget = 0u;
        guides[pixel_idx] = out_guide;
        return;
    }

    let raw_energy_spec = clamp(
        max(surf.spec_luminance, 0.0) / max(max(surf.spec_luminance, 0.0) + max(surf.diff_luminance, 0.0), 1.0e-6),
        0.0,
        1.0,
    );
    let spec_prob = select(
        raw_energy_spec,
        specular_lobe_sampling_probability(surf.spec_luminance, surf.diff_luminance, roughness),
        (uniforms.flags & FLAG_BOOST_DIELECTRIC_SPEC) != 0u,
    );

    let passes_roughness_gate = roughness <= clamp(uniforms.roughness_gate, 0.0, 1.0);
    let is_transmissive = ((surf.surface_flags & SURF_FLAG_TRANSMISSIVE) != 0u) || (transmission > 0.01);
    let max_bounces = max(uniforms.max_transmission_bounces, 1u);

    var route = LOBE_ROUTE_DIFFUSE;
    var final_spec_prob = spec_prob;
    var final_trans_prob = 0.0;
    var final_diff_prob = clamp(1.0 - spec_prob, 0.0, 1.0);
    var psr_weight = select(0.5, 1.0, passes_roughness_gate);
    var bounce_budget: u32 = 1u;

    if (surf.material_class == MAT_HOSIERY
        && (uniforms.flags & FLAG_ROUTE_REFRACTIVE_HOSIERY) != 0u
        && is_transmissive) {
        // Beer-Lambert denier transmittance coupled with grazing Fresnel sheen.
        let denier_sigma = max(surf.hosiery_denier, 1.0) * 0.018;
        let optical_path = 1.0 / ndotv;
        let beer_trans = clamp(exp(-denier_sigma * optical_path), 0.0, 1.0);
        let effective_trans = clamp(max(transmission, beer_trans) * alpha, 0.0, 1.0);
        let sheen_boost = schlick_fresnel(0.04, ndotv) * 0.35;

        final_spec_prob = clamp(max(spec_prob, sheen_boost), 0.0, 1.0);
        let remain = max(1.0 - final_spec_prob, 0.0);
        final_trans_prob = remain * effective_trans;
        final_diff_prob = max(remain - final_trans_prob, 0.0);
        route = LOBE_ROUTE_TRANSMISSION_REFRACT;
        psr_weight = clamp(1.0 - 0.5 * effective_trans, 0.25, 1.0);
        bounce_budget = min(max_bounces, 3u);
    } else if (surf.material_class == MAT_HOLOGRAPHIC_FOIL
        && (uniforms.flags & FLAG_ROUTE_HOLOGRAPHIC_FOIL) != 0u) {
        let foil_refl = thin_film_reflectance_factor(
            effective_ior,
            uniforms.thin_film_thickness_nm,
            ndotv,
            uniforms.foil_anisotropy,
        );
        final_spec_prob = clamp(max(spec_prob, foil_refl), 0.0, 1.0);
        final_trans_prob = 0.0;
        final_diff_prob = max(1.0 - final_spec_prob, 0.0);
        route = LOBE_ROUTE_FOIL_IRIDESCENT;
        psr_weight = select(0.75, 1.0, passes_roughness_gate);
        bounce_budget = min(max_bounces, 2u);
    } else if (surf.material_class == MAT_CONDUCTOR || metallic > 0.5) {
        final_spec_prob = clamp(max(spec_prob, metallic), 0.0, 1.0);
        final_trans_prob = 0.0;
        final_diff_prob = max(1.0 - final_spec_prob, 0.0);
        route = LOBE_ROUTE_CONDUCTOR_SPEC;
        psr_weight = select(0.65, 1.0, passes_roughness_gate);
        bounce_budget = 1u;
    } else if (is_transmissive) {
        final_spec_prob = spec_prob;
        let remain = max(1.0 - final_spec_prob, 0.0);
        final_trans_prob = remain * transmission;
        final_diff_prob = max(remain - final_trans_prob, 0.0);
        route = LOBE_ROUTE_TRANSMISSION_REFRACT;
        psr_weight = clamp(1.0 - 0.4 * transmission, 0.3, 1.0);
        bounce_budget = min(max_bounces, 3u);
    } else if (passes_roughness_gate && final_spec_prob >= 0.5) {
        route = LOBE_ROUTE_DIELECTRIC_SPEC;
        psr_weight = 1.0;
        bounce_budget = 1u;
    } else {
        route = LOBE_ROUTE_DIFFUSE;
        psr_weight = 1.0;
        bounce_budget = 1u;
    }

    out_guide.packed_rmt_mask = pack_rmt_mask(roughness, metallic, max(transmission, final_trans_prob), route);
    out_guide.specular_lobe_prob = final_spec_prob;
    out_guide.transmission_prob = final_trans_prob;
    out_guide.diffuse_prob = final_diff_prob;
    out_guide.psr_weight = clamp(psr_weight, 0.0, 1.0);
    out_guide.lobe_route = route;
    out_guide.bounce_budget = bounce_budget;
    guides[pixel_idx] = out_guide;
}
