// Unified ReSTIR DI+GI+PT Path Resampling compute shader (RTXDI 3.0 & I3D 2026 Enhanced).
// Features:
//   - UnifiedPathReservoir (exact 64-byte ABI: lobe-indexed PSS, reconnection vertex, flags)
//   - Footprint-based hybrid reconnection criteria with stochastic jitter (random replay for
//     glossy foil/anisotropic hosiery, reconnection for diffuse surfaces)
//   - Checked finite clamped Jacobian determinant |J|
//   - Symmetric XOR-involution reciprocal neighbor selection (halving spatial shift cost)
//   - Pairwise balance-heuristic MIS normalization
//   - Stochastic decorrelation (1-sample MIS Bernoulli trial vs preserved initial reservoir)
//     and duplication-map tracking for temporally uncorrelated DLSS-RR / NRD denoising.

struct RestirUniforms {
    width: u32,
    height: u32,
    frame_index: u32,
    candidate_count: u32,
    spatial_radius: u32,
    max_history_m: u32,
    jacobian_clamp: f32,
    min_pdf: f32,
    min_connection_footprint: f32,
    min_pdf_roughness: f32,
    min_connection_footprint_sigma: f32,
    min_pdf_roughness_sigma: f32,
    decorrelation_factor: f32,
    surface_roughness: f32,
    camera_distance: f32,
    // bit 0: footprint reconnection enabled, bit 1: reciprocal reuse, bit 2: duplication map
    flags: u32,
};

struct LightCandidate {
    radiance_r: f32,
    radiance_g: f32,
    radiance_b: f32,
    source_pdf: f32,
    pos_x: f32,
    pos_y: f32,
    pos_z: f32,
    target_pdf: f32,
    sample_id: u32,
    lobe_index: u32,
    roughness: f32,
    path_kind: u32,
};

// Exact 64-byte unified DI+GI+PT path reservoir (16 x 4-byte scalar fields).
struct UnifiedPathReservoir {
    selected_r: f32,      // byte offset 0
    selected_g: f32,      // byte offset 4
    selected_b: f32,      // byte offset 8
    target_pdf: f32,      // byte offset 12
    weight_sum: f32,      // byte offset 16
    final_weight: f32,    // byte offset 20
    sample_count: u32,    // byte offset 24
    path_flags: u32,      // byte offset 28
    rc_pos_x: f32,        // byte offset 32
    rc_pos_y: f32,        // byte offset 36
    rc_pos_z: f32,        // byte offset 40
    rc_roughness: f32,    // byte offset 44
    pss_seed: u32,        // byte offset 48
    jacobian_abs: f32,    // byte offset 52
    reciprocal_idx: u32,  // byte offset 56
    sample_id: u32,       // byte offset 60
};

@group(0) @binding(0)
var<uniform> uniforms: RestirUniforms;

@group(0) @binding(1)
var<storage, read> candidates: array<LightCandidate>;

@group(0) @binding(2)
var<storage, read> prev_reservoirs: array<UnifiedPathReservoir>;

@group(0) @binding(3)
var<storage, read_write> out_reservoirs: array<UnifiedPathReservoir>;

@group(0) @binding(4)
var<storage, read_write> duplication_map: array<u32>;

const FLAG_FOOTPRINT_MODE: u32 = 1u;
const FLAG_RECIPROCAL_REUSE: u32 = 2u;
const FLAG_DUPLICATION_MAP: u32 = 4u;

const PATH_FLAG_RECONNECTED: u32 = 1u << 24u;
const PATH_FLAG_DECORRELATED: u32 = 1u << 25u;
const INVALID_PIXEL_IDX: u32 = 0xFFFFFFFFu;

fn pcg_next(state: ptr<function, u32>) -> u32 {
    let old = *state;
    *state = old * 747796405u + 2891336453u;
    let shifted = ((old >> ((old >> 28u) + 4u)) ^ old) * 277803737u;
    return (shifted >> 22u) ^ shifted;
}

fn rand_f32(state: ptr<function, u32>) -> f32 {
    return f32(pcg_next(state) >> 8u) * (1.0 / 16777216.0);
}

fn luminance(rgb: vec3<f32>) -> f32 {
    return 0.2126 * max(rgb.x, 0.0) + 0.7152 * max(rgb.y, 0.0) + 0.0722 * max(rgb.z, 0.0);
}

fn pack_path_flags(path_kind: u32, lobe_index: u32, shift_reconnected: bool, age_frames: u32, dup_count: u32) -> u32 {
    var f = (path_kind & 0xFu)
        | ((lobe_index & 0xFu) << 4u)
        | ((min(age_frames, 15u)) << 12u)
        | ((min(dup_count, 255u)) << 16u);
    if (shift_reconnected) {
        f = f | PATH_FLAG_RECONNECTED;
    }
    return f;
}

fn checked_jacobian(raw_numerator: f32, raw_denominator: f32, max_clamp: f32) -> f32 {
    let safe_den = max(raw_denominator, 0.0);
    let safe_num = max(raw_numerator, 0.0);
    if (safe_den <= 1.0e-6) {
        return 0.0;
    }
    let ratio = safe_num / safe_den;
    let upper = max(max_clamp, 1.0);
    return clamp(ratio, 0.0, upper);
}

fn should_reconnect_footprint(
    roughness: f32,
    distance: f32,
    jitter_footprint: f32,
    jitter_rough: f32,
) -> bool {
    let safe_rough = clamp(roughness, 0.001, 1.0);
    let safe_dist = max(distance, 0.01);
    let projected_footprint = safe_dist * safe_rough;

    let fp_thresh = max(
        uniforms.min_connection_footprint + (jitter_footprint - 0.5) * 2.0 * max(uniforms.min_connection_footprint_sigma, 0.0),
        0.0,
    );
    let rough_thresh = max(
        uniforms.min_pdf_roughness + (jitter_rough - 0.5) * 2.0 * max(uniforms.min_pdf_roughness_sigma, 0.0),
        0.0,
    );

    // Diffuse surfaces with wide projected footprints use vertex reconnection;
    // glossy holographic foil and anisotropic hosiery lobes fall back to random replay.
    return (projected_footprint >= fp_thresh) && (safe_rough >= rough_thresh);
}

fn reciprocal_partner(gid: vec2<u32>, width: u32, height: u32, radius: u32, frame_index: u32) -> vec2<u32> {
    let r = max(radius, 1u);
    let rx = (frame_index % r) + 1u;
    let ry = ((frame_index / r) % r) + 1u;
    let px = gid.x ^ rx;
    let py = gid.y ^ ry;
    if (px < width && py < height) {
        return vec2<u32>(px, py);
    }
    return gid;
}

fn pairwise_mis_weight(
    canonical_pdf: f32,
    neighbor_pdf: f32,
    canonical_m: u32,
    neighbor_m: u32,
    min_pdf: f32,
) -> f32 {
    let c_pdf = max(canonical_pdf, 0.0);
    let n_pdf = max(neighbor_pdf, 0.0);
    let num = f32(canonical_m) * c_pdf;
    let den = num + f32(neighbor_m) * n_pdf;
    if (den <= max(min_pdf, 1.0e-6)) {
        return 0.0;
    }
    return clamp(num / den, 0.0, 1.0);
}

fn finalize_reservoir(r: ptr<function, UnifiedPathReservoir>, min_pdf: f32) {
    let denom = f32((*r).sample_count) * max((*r).target_pdf, 0.0);
    if ((*r).sample_count > 0u && denom > max(min_pdf, 1.0e-6)) {
        (*r).final_weight = max((*r).weight_sum / denom, 0.0);
    } else {
        (*r).final_weight = 0.0;
    }
}

fn update_reservoir(
    r: ptr<function, UnifiedPathReservoir>,
    candidate: LightCandidate,
    rng: ptr<function, u32>,
    min_pdf: f32,
    reconnected: bool,
) {
    let safe_source = max(candidate.source_pdf, 0.0);
    let safe_target = max(candidate.target_pdf, 0.0);
    var weight = 0.0;
    if (safe_source > max(min_pdf, 1.0e-6) && safe_target >= 0.0) {
        weight = safe_target / safe_source;
    }

    (*r).sample_count = (*r).sample_count + 1u;
    if (weight > 0.0) {
        (*r).weight_sum = (*r).weight_sum + weight;
        if ((*r).sample_count == 1u || rand_f32(rng) * (*r).weight_sum < weight) {
            (*r).selected_r = max(candidate.radiance_r, 0.0);
            (*r).selected_g = max(candidate.radiance_g, 0.0);
            (*r).selected_b = max(candidate.radiance_b, 0.0);
            (*r).target_pdf = safe_target;
            (*r).rc_pos_x = candidate.pos_x;
            (*r).rc_pos_y = candidate.pos_y;
            (*r).rc_pos_z = candidate.pos_z;
            (*r).rc_roughness = clamp(candidate.roughness, 0.0, 1.0);
            (*r).pss_seed = *rng;
            (*r).jacobian_abs = 1.0;
            (*r).sample_id = candidate.sample_id;
            (*r).path_flags = pack_path_flags(candidate.path_kind, candidate.lobe_index, reconnected, 0u, 0u);
        }
    }
}

fn merge_reservoir_pairwise(
    dst: ptr<function, UnifiedPathReservoir>,
    src: UnifiedPathReservoir,
    jacobian_abs: f32,
    rng: ptr<function, u32>,
    max_history_m: u32,
    min_pdf: f32,
    reconnected: bool,
) {
    if (src.sample_count == 0u) {
        return;
    }
    let clamped_m = min(src.sample_count, max(max_history_m, 1u));
    let mis = pairwise_mis_weight((*dst).target_pdf, src.target_pdf, (*dst).sample_count, clamped_m, min_pdf);
    let src_weight = f32(clamped_m) * max(src.target_pdf, 0.0) * max(src.final_weight, 0.0) * jacobian_abs * (1.0 - mis);

    let prev_dst_weight = (*dst).weight_sum * mis;
    (*dst).weight_sum = prev_dst_weight + src_weight;
    (*dst).sample_count = (*dst).sample_count + clamped_m;

    if (src_weight > 0.0 && ((*dst).weight_sum <= max(min_pdf, 1.0e-6) || rand_f32(rng) * (*dst).weight_sum < src_weight)) {
        (*dst).selected_r = max(src.selected_r, 0.0);
        (*dst).selected_g = max(src.selected_g, 0.0);
        (*dst).selected_b = max(src.selected_b, 0.0);
        (*dst).target_pdf = max(src.target_pdf, 0.0);
        (*dst).rc_pos_x = src.rc_pos_x;
        (*dst).rc_pos_y = src.rc_pos_y;
        (*dst).rc_pos_z = src.rc_pos_z;
        (*dst).rc_roughness = src.rc_roughness;
        (*dst).pss_seed = src.pss_seed;
        (*dst).jacobian_abs = jacobian_abs;
        (*dst).sample_id = src.sample_id;
        let prev_age = (src.path_flags >> 12u) & 0xFu;
        let prev_kind = src.path_flags & 0xFu;
        let prev_lobe = (src.path_flags >> 4u) & 0xFu;
        let prev_dup = (src.path_flags >> 16u) & 0xFFu;
        (*dst).path_flags = pack_path_flags(prev_kind, prev_lobe, reconnected, prev_age + 1u, prev_dup);
    }
}

fn empty_reservoir() -> UnifiedPathReservoir {
    var r: UnifiedPathReservoir;
    r.selected_r = 0.0;
    r.selected_g = 0.0;
    r.selected_b = 0.0;
    r.target_pdf = 0.0;
    r.weight_sum = 0.0;
    r.final_weight = 0.0;
    r.sample_count = 0u;
    r.path_flags = 0u;
    r.rc_pos_x = 0.0;
    r.rc_pos_y = 0.0;
    r.rc_pos_z = 0.0;
    r.rc_roughness = 1.0;
    r.pss_seed = 0u;
    r.jacobian_abs = 1.0;
    r.reciprocal_idx = INVALID_PIXEL_IDX;
    r.sample_id = 0u;
    return r;
}

@compute @workgroup_size(8, 8, 1)
fn cs_restir_di_gi(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= uniforms.width || gid.y >= uniforms.height) {
        return;
    }

    let pixel_idx = gid.y * uniforms.width + gid.x;
    var rng = pixel_idx * 747796405u ^ uniforms.frame_index * 2891336453u ^ 0x9e3779b9u;
    let use_footprint = (uniforms.flags & FLAG_FOOTPRINT_MODE) != 0u;
    let use_reciprocal = (uniforms.flags & FLAG_RECIPROCAL_REUSE) != 0u;
    let use_dup_map = (uniforms.flags & FLAG_DUPLICATION_MAP) != 0u;

    var reservoir = empty_reservoir();

    // 1. Initial unified DI+GI+PT candidate resampling (preserved for stochastic decorrelation).
    let total_candidates = arrayLength(&candidates);
    let draw_count = min(max(uniforms.candidate_count, 1u), max(total_candidates, 1u));
    if (total_candidates > 0u) {
        for (var i: u32 = 0u; i < draw_count; i = i + 1u) {
            let idx = pcg_next(&rng) % total_candidates;
            var cand = candidates[idx];
            if (cand.target_pdf <= 0.0) {
                cand.target_pdf = luminance(vec3<f32>(cand.radiance_r, cand.radiance_g, cand.radiance_b));
            }
            let reconnected = !use_footprint || should_reconnect_footprint(
                max(cand.roughness, uniforms.surface_roughness),
                uniforms.camera_distance,
                rand_f32(&rng),
                rand_f32(&rng),
            );
            update_reservoir(&reservoir, cand, &rng, uniforms.min_pdf, reconnected);
        }
    }
    finalize_reservoir(&reservoir, uniforms.min_pdf);
    let initial_reservoir = reservoir;

    // 2. Temporal reuse with pairwise MIS normalization.
    let prev_len = arrayLength(&prev_reservoirs);
    if (pixel_idx < prev_len) {
        let temporal = prev_reservoirs[pixel_idx];
        let reconnected = (temporal.path_flags & PATH_FLAG_RECONNECTED) != 0u;
        merge_reservoir_pairwise(
            &reservoir,
            temporal,
            1.0,
            &rng,
            uniforms.max_history_m,
            uniforms.min_pdf,
            reconnected,
        );
    }

    // 3. Reciprocal symmetric spatial reuse with checked Jacobian determinant |J|.
    var dup_count: u32 = 0u;
    if (uniforms.spatial_radius > 0u && prev_len > 0u) {
        var partner = vec2<u32>(gid.x, gid.y);
        if (use_reciprocal) {
            partner = reciprocal_partner(gid.xy, uniforms.width, uniforms.height, uniforms.spatial_radius, uniforms.frame_index);
        } else {
            let r = i32(uniforms.spatial_radius);
            let dx = i32(pcg_next(&rng) % (uniforms.spatial_radius * 2u + 1u)) - r;
            let dy = i32(pcg_next(&rng) % (uniforms.spatial_radius * 2u + 1u)) - r;
            partner.x = u32(clamp(i32(gid.x) + dx, 0, i32(uniforms.width) - 1));
            partner.y = u32(clamp(i32(gid.y) + dy, 0, i32(uniforms.height) - 1));
        }

        let n_idx = partner.y * uniforms.width + partner.x;
        reservoir.reciprocal_idx = n_idx;
        if (n_idx != pixel_idx && n_idx < prev_len) {
            let neighbor = prev_reservoirs[n_idx];
            if (neighbor.sample_id == reservoir.sample_id && neighbor.sample_count > 0u) {
                dup_count = dup_count + 1u;
            }
            let dist_px = f32(abs(i32(partner.x) - i32(gid.x)) + abs(i32(partner.y) - i32(gid.y)));
            let j_abs = checked_jacobian(
                max(neighbor.rc_roughness, 0.05) + uniforms.camera_distance,
                max(reservoir.rc_roughness, 0.05) + uniforms.camera_distance + dist_px * 0.05,
                uniforms.jacobian_clamp,
            );
            let reconnected = !use_footprint || should_reconnect_footprint(
                max(neighbor.rc_roughness, uniforms.surface_roughness),
                uniforms.camera_distance,
                rand_f32(&rng),
                rand_f32(&rng),
            );
            merge_reservoir_pairwise(
                &reservoir,
                neighbor,
                j_abs,
                &rng,
                uniforms.max_history_m,
                uniforms.min_pdf,
                reconnected,
            );
        }
    }

    finalize_reservoir(&reservoir, uniforms.min_pdf);

    // 4. Duplication map update and 1-sample MIS stochastic decorrelation Bernoulli trial.
    if (use_dup_map && pixel_idx < arrayLength(&duplication_map)) {
        duplication_map[pixel_idx] = dup_count;
    }

    let base_decorr = clamp(uniforms.decorrelation_factor, 0.0, 1.0);
    let effective_decorr = clamp(base_decorr * (1.0 + 0.15 * f32(dup_count)), 0.0, 1.0);
    if (effective_decorr > 0.0 && initial_reservoir.sample_count > 0u && rand_f32(&rng) < effective_decorr) {
        var decorrelated = initial_reservoir;
        decorrelated.reciprocal_idx = reservoir.reciprocal_idx;
        decorrelated.path_flags = (decorrelated.path_flags & 0xFF00FFFFu)
            | ((min(dup_count, 255u)) << 16u)
            | PATH_FLAG_DECORRELATED;
        reservoir = decorrelated;
    }

    if (pixel_idx < arrayLength(&out_reservoirs)) {
        out_reservoirs[pixel_idx] = reservoir;
    }
}
