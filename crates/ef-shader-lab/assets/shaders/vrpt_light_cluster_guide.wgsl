// Portable Variable-Rate Path Tracing (VRPT) per-tile ray-allocation and
// clustered many-light DI importance-guidance compute shader.
// Reallocates rays from smooth low-variance tiles toward high-variance
// silhouette, specular foil, sheer hosiery, and animated-mesh tiles while
// emitting deterministic budget-clamped rays-per-pixel in [1, max_rpp].

struct VrptGuideUniforms {
    tile_count_x: u32,
    tile_count_y: u32,
    frame_index: u32,
    light_cluster_count: u32,
    min_rpp: u32,
    max_rpp: u32,
    target_avg_rpp: f32,
    variance_weight: f32,
    silhouette_weight: f32,
    specular_foil_weight: f32,
    hosiery_weight: f32,
    skinned_priority_weight: f32,
    total_ray_budget: u32,
    mean_priority: f32,
    // bit 0: enforce global budget clamp, bit 1: clustered DI importance selection
    flags: u32,
    pad0: u32,
};

struct VrptTileMetric {
    luminance_variance: f32,
    silhouette_edge_score: f32,
    specular_foil_fraction: f32,
    hosiery_fraction: f32,
    skinned_coverage: f32,
    world_pos_x: f32,
    world_pos_y: f32,
    world_pos_z: f32,
};

struct LightClusterGuide {
    center_x: f32,
    center_y: f32,
    center_z: f32,
    radius: f32,
    flux_luminance: f32,
    light_count: u32,
    // bit 0: shadow-casting, bit 1: area/rect light
    cluster_flags: u32,
    pad0: u32,
};

struct VrptTileAllocation {
    rays_per_pixel: u32,
    priority_score: f32,
    selected_cluster_id: u32,
    selected_cluster_pdf: f32,
    cluster_importance: f32,
    di_sample_count: u32,
    // bit 0: budget-clamped, bit 1: hero/high-priority tile, bit 2: valid cluster selected
    tile_flags: u32,
    reserved_seed: u32,
};

const MAX_CLUSTER_SCAN: u32 = 64u;
const INVALID_CLUSTER_ID: u32 = 0xFFFFFFFFu;

const FLAG_BUDGET_CLAMP: u32 = 1u;
const FLAG_CLUSTER_DI_GUIDE: u32 = 2u;

const TILE_FLAG_BUDGET_CLAMPED: u32 = 1u;
const TILE_FLAG_HIGH_PRIORITY: u32 = 2u;
const TILE_FLAG_VALID_CLUSTER: u32 = 4u;

const CLUSTER_FLAG_SHADOW_CASTING: u32 = 1u;
const CLUSTER_FLAG_AREA_LIGHT: u32 = 2u;

@group(0) @binding(0)
var<uniform> uniforms: VrptGuideUniforms;

@group(0) @binding(1)
var<storage, read> tile_metrics: array<VrptTileMetric>;

@group(0) @binding(2)
var<storage, read> light_clusters: array<LightClusterGuide>;

@group(0) @binding(3)
var<storage, read_write> outputs: array<VrptTileAllocation>;

// [0] = atomic extra-ray budget cursor consumed above the 1-rpp baseline.
@group(0) @binding(4)
var<storage, read_write> budget_counter: array<atomic<u32>>;

fn pcg_hash(seed: u32) -> u32 {
    let state = seed * 747796405u + 2891336453u;
    let shifted = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (shifted >> 22u) ^ shifted;
}

fn rand_unit(seed: u32) -> f32 {
    return clamp(f32(pcg_hash(seed) >> 8u) * (1.0 / 16777216.0), 0.0, 0.9999999);
}

fn compute_tile_priority(metric: VrptTileMetric) -> f32 {
    let v = max(metric.luminance_variance, 0.0) * max(uniforms.variance_weight, 0.0);
    let s = clamp(metric.silhouette_edge_score, 0.0, 1.0) * max(uniforms.silhouette_weight, 0.0);
    let f = clamp(metric.specular_foil_fraction, 0.0, 1.0) * max(uniforms.specular_foil_weight, 0.0);
    let h = clamp(metric.hosiery_fraction, 0.0, 1.0) * max(uniforms.hosiery_weight, 0.0);
    let k = clamp(metric.skinned_coverage, 0.0, 1.0) * max(uniforms.skinned_priority_weight, 0.0);
    return max(0.05 + v + s + f + h + k, 0.05);
}

fn cluster_weight_for_tile(cluster: LightClusterGuide, tile_pos: vec3<f32>) -> f32 {
    if (cluster.light_count == 0u || cluster.flux_luminance <= 0.0) {
        return 0.0;
    }
    let delta = vec3<f32>(cluster.center_x, cluster.center_y, cluster.center_z) - tile_pos;
    let dist_sq = dot(delta, delta);
    let rad = max(cluster.radius, 0.25);
    let atten = 1.0 / max(dist_sq + rad * rad * 0.25, 0.25);
    let shadow_boost = select(1.0, 1.25, (cluster.cluster_flags & CLUSTER_FLAG_SHADOW_CASTING) != 0u);
    let area_boost = select(1.0, 1.15, (cluster.cluster_flags & CLUSTER_FLAG_AREA_LIGHT) != 0u);
    return max(cluster.flux_luminance * f32(cluster.light_count) * atten * shadow_boost * area_boost, 0.0);
}

fn reserve_extra_rays(requested_extra: u32, max_extra_budget: u32) -> u32 {
    if (requested_extra == 0u || max_extra_budget == 0u) {
        return 0u;
    }
    let observed = atomicLoad(&budget_counter[0]);
    if (observed >= max_extra_budget) {
        return 0u;
    }
    let bounded_req = min(requested_extra, max_extra_budget - observed);
    let prev = atomicAdd(&budget_counter[0], bounded_req);
    if (prev >= max_extra_budget) {
        return 0u;
    }
    return min(bounded_req, max_extra_budget - prev);
}

@compute @workgroup_size(8, 8, 1)
fn cs_vrpt_light_cluster_guide(@builtin(global_invocation_id) gid: vec3<u32>) {
    let tx = gid.x;
    let ty = gid.y;
    if (tx >= uniforms.tile_count_x || ty >= uniforms.tile_count_y) {
        return;
    }

    let tile_count = uniforms.tile_count_x * uniforms.tile_count_y;
    let tile_idx = ty * uniforms.tile_count_x + tx;
    if (tile_idx >= arrayLength(&tile_metrics)
        || tile_idx >= arrayLength(&outputs)
        || arrayLength(&budget_counter) < 1u) {
        return;
    }

    let metric = tile_metrics[tile_idx];
    let tile_pos = vec3<f32>(metric.world_pos_x, metric.world_pos_y, metric.world_pos_z);
    let priority = compute_tile_priority(metric);
    let norm_mean = max(uniforms.mean_priority, 0.05);

    let safe_min_rpp = max(uniforms.min_rpp, 1u);
    let safe_max_rpp = max(uniforms.max_rpp, safe_min_rpp);
    let target_avg = max(uniforms.target_avg_rpp, 1.0);
    let scaled_rpp = round((priority / norm_mean) * target_avg);
    let clamped_f = clamp(scaled_rpp, f32(safe_min_rpp), f32(safe_max_rpp));
    var final_rpp = clamp(u32(clamped_f), 1u, safe_max_rpp);
    var tile_flags: u32 = 0u;

    if (priority >= norm_mean * 1.35) {
        tile_flags = tile_flags | TILE_FLAG_HIGH_PRIORITY;
    }

    // Clamp extra rays above the 1-rpp baseline against the global frame budget.
    if ((uniforms.flags & FLAG_BUDGET_CLAMP) != 0u) {
        let baseline = tile_count;
        let max_extra = select(0u, uniforms.total_ray_budget - baseline, uniforms.total_ray_budget > baseline);
        let desired_extra = select(0u, final_rpp - 1u, final_rpp > 1u);
        let granted_extra = reserve_extra_rays(desired_extra, max_extra);
        if (granted_extra < desired_extra) {
            tile_flags = tile_flags | TILE_FLAG_BUDGET_CLAMPED;
        }
        final_rpp = clamp(1u + granted_extra, 1u, safe_max_rpp);
    }

    let seed = pcg_hash((tile_idx * 4099u) ^ (uniforms.frame_index * 13159u) ^ 0x85EBCA6Bu);
    var selected_cluster = INVALID_CLUSTER_ID;
    var selected_pdf = 0.0;
    var total_weight = 0.0;

    if ((uniforms.flags & FLAG_CLUSTER_DI_GUIDE) != 0u) {
        let cluster_cap = min(
            min(uniforms.light_cluster_count, arrayLength(&light_clusters)),
            MAX_CLUSTER_SCAN,
        );
        // Pass 1: total importance weight across candidate light clusters.
        for (var i: u32 = 0u; i < cluster_cap; i = i + 1u) {
            total_weight = total_weight + cluster_weight_for_tile(light_clusters[i], tile_pos);
        }
        // Pass 2: deterministic inverse-CDF cluster selection.
        if (total_weight > 1.0e-6) {
            let sample_threshold = rand_unit(seed) * total_weight;
            var accum = 0.0;
            for (var i: u32 = 0u; i < cluster_cap; i = i + 1u) {
                let w = cluster_weight_for_tile(light_clusters[i], tile_pos);
                accum = accum + w;
                if (accum >= sample_threshold) {
                    selected_cluster = i;
                    selected_pdf = clamp(w / total_weight, 0.0, 1.0);
                    tile_flags = tile_flags | TILE_FLAG_VALID_CLUSTER;
                    break;
                }
            }
            if (selected_cluster == INVALID_CLUSTER_ID && cluster_cap > 0u) {
                selected_cluster = cluster_cap - 1u;
                let last_w = cluster_weight_for_tile(light_clusters[selected_cluster], tile_pos);
                selected_pdf = clamp(last_w / total_weight, 0.0, 1.0);
                tile_flags = tile_flags | TILE_FLAG_VALID_CLUSTER;
            }
        }
    }

    let di_samples = select(0u, clamp(final_rpp * 2u, 1u, safe_max_rpp * 2u), selected_cluster != INVALID_CLUSTER_ID);

    var alloc: VrptTileAllocation;
    alloc.rays_per_pixel = final_rpp;
    alloc.priority_score = priority;
    alloc.selected_cluster_id = selected_cluster;
    alloc.selected_cluster_pdf = selected_pdf;
    alloc.cluster_importance = total_weight;
    alloc.di_sample_count = di_samples;
    alloc.tile_flags = tile_flags;
    alloc.reserved_seed = seed;
    outputs[tile_idx] = alloc;
}
