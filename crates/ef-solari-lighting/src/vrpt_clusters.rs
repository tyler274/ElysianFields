//! Variable-Rate Path Tracing (VRPT) and MegaLights / clustered DI guidance budgeter.
//!
//! Redistributes rays from smooth low-variance tiles onto high-variance silhouette,
//! specular, foil, hosiery, and animated skinned-cluster tiles while conserving the
//! exact per-frame total ray budget.

use ef_virtual_geometry::{CameraView, SkinnedMeshletAssembly};
use serde::{Deserialize, Serialize};

use crate::SolariError;
use crate::psr_materials::PsrMaterialClass;

/// Per-tile guidance statistics consumed by the VRPT ray budgeter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VrptTileInput {
    /// Stable tile index within the current frame.
    pub tile_id: u32,
    /// Estimated luminance variance from the prior frame (`>= 0`).
    pub variance: f32,
    /// Whether the tile intersects a geometric silhouette discontinuity.
    pub silhouette_edge: bool,
    /// Dominant PSR material class covering the tile.
    pub material_class: PsrMaterialClass,
    /// Number of MegaLights / clustered DI candidate lights overlapping this tile.
    pub cluster_light_count: u32,
    /// Priority derived from visible [`SkinnedMeshletAssembly`] clusters (`>= 0`).
    pub skinned_cluster_priority: f32,
}

/// Final ray and clustered-DI candidate allocation for a single screen tile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VrptTileAllocation {
    /// Matching screen tile identifier.
    pub tile_id: u32,
    /// Floor ray count guaranteed to the tile.
    pub base_rays: u32,
    /// Final allocated ray count after redistribution.
    pub allocated_rays: u32,
    /// Computed deterministic importance priority score.
    pub priority_score: f32,
    /// Active MegaLights candidate cap scaled by the tile's light cluster density.
    pub mega_light_candidates: u32,
}

/// Frame-wide VRPT allocation report verifying exact ray-budget conservation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VrptFrameBudget {
    /// Requested total ray budget for the frame.
    pub total_ray_budget: u64,
    /// Exact sum of `allocated_rays` across all tiles.
    pub total_allocated_rays: u64,
    /// Whether `total_allocated_rays == total_ray_budget` holds identically.
    pub exact_conservation_ok: bool,
    /// Minimum allocated rays observed on any tile.
    pub min_rays_per_tile: u32,
    /// Maximum allocated rays observed on any tile.
    pub max_rays_per_tile: u32,
    /// Ratio of highest-priority tile rays to lowest-priority tile rays.
    pub hero_to_smooth_ratio: f32,
    /// Number of visible skinned meshlet clusters linked to this budget.
    pub visible_skinned_clusters: usize,
    /// Per-tile ray allocations ordered by input tile order.
    pub allocations: Vec<VrptTileAllocation>,
}

/// Score animated-mesh lighting priority from an [`ef_virtual_geometry::SkinnedMeshletAssembly`].
///
/// Returns `(cluster_id, priority)` pairs for every cluster; culled clusters receive `0.0`.
pub fn score_skinned_cluster_priorities(
    assembly: &SkinnedMeshletAssembly,
    camera: &CameraView,
) -> Result<Vec<(u32, f32)>, SolariError> {
    let planes = camera.frustum_planes()?;
    let mut scores = Vec::with_capacity(assembly.clusters.len());
    for cluster in &assembly.clusters {
        let visible = assembly.is_cluster_visible(cluster.cluster_id, camera.position, &planes)?;
        if !visible {
            scores.push((cluster.cluster_id, 0.0));
            continue;
        }
        let dx = cluster.envelope_bounds.center[0] - camera.position[0];
        let dy = cluster.envelope_bounds.center[1] - camera.position[1];
        let dz = cluster.envelope_bounds.center[2] - camera.position[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt().max(0.25);
        let raw_weight = cluster.envelope_bounds.radius / dist;
        let projected_weight = if raw_weight.is_finite() {
            raw_weight.clamp(0.05, 4.0)
        } else {
            0.05
        };
        let bone_factor = 1.0 + (cluster.bone_palette.len() as f32) * 0.08;
        scores.push((cluster.cluster_id, projected_weight * bone_factor));
    }
    Ok(scores)
}

/// Allocate VRPT rays across `tiles` while strictly conserving `total_ray_budget`.
pub fn allocate_vrpt_ray_budget(
    tiles: &[VrptTileInput],
    total_ray_budget: u64,
    min_rays_per_tile: u32,
    max_rays_per_tile: u32,
    visible_skinned_clusters: usize,
) -> Result<VrptFrameBudget, SolariError> {
    if tiles.is_empty() {
        return Err(SolariError::InvalidVrptBudget("tile list cannot be empty"));
    }
    if min_rays_per_tile > max_rays_per_tile {
        return Err(SolariError::InvalidVrptBudget(
            "min_rays_per_tile cannot exceed max_rays_per_tile",
        ));
    }
    let tile_count = tiles.len() as u64;
    let min_total = tile_count
        .checked_mul(min_rays_per_tile as u64)
        .ok_or(SolariError::ArithmeticOverflow("vrpt min total rays"))?;
    let max_total = tile_count
        .checked_mul(max_rays_per_tile as u64)
        .ok_or(SolariError::ArithmeticOverflow("vrpt max total rays"))?;
    if total_ray_budget < min_total || total_ray_budget > max_total {
        return Err(SolariError::InvalidVrptBudget(
            "total_ray_budget lies outside [min*tiles, max*tiles]",
        ));
    }

    let mut scores = Vec::with_capacity(tiles.len());
    for tile in tiles {
        if !tile.variance.is_finite() || tile.variance < 0.0 {
            return Err(SolariError::NonFiniteOrOutOfRange("tile variance"));
        }
        if !tile.skinned_cluster_priority.is_finite() || tile.skinned_cluster_priority < 0.0 {
            return Err(SolariError::NonFiniteOrOutOfRange(
                "tile skinned_cluster_priority",
            ));
        }
        let edge_boost = if tile.silhouette_edge {
            1.65_f64
        } else {
            1.0_f64
        };
        let light_boost = 1.0_f64 + ((1.0_f64 + f64::from(tile.cluster_light_count)).ln() * 0.25);
        let skin_boost = 1.0_f64 + f64::from(tile.skinned_cluster_priority) * 0.45;
        let base_signal = 0.20_f64 + f64::from(tile.variance) * 4.0_f64;
        let score = base_signal
            * edge_boost
            * light_boost
            * skin_boost
            * f64::from(tile.material_class.vrpt_priority_weight());
        let clamped_score = if score.is_finite() {
            score.clamp(1.0e-4, 1.0e12)
        } else {
            1.0e12
        };
        scores.push(clamped_score);
    }

    let mut rays = vec![min_rays_per_tile; tiles.len()];
    let mut remaining = total_ray_budget - min_total;

    // Iterative water-filling distribution with largest-remainder rounding to honor caps exactly.
    while remaining > 0 {
        let mut active_indices = Vec::new();
        let mut weight_sum = 0.0_f64;
        for (i, &r) in rays.iter().enumerate() {
            if r < max_rays_per_tile {
                active_indices.push(i);
                weight_sum += scores[i];
            }
        }
        if active_indices.is_empty() || weight_sum <= 0.0 {
            break;
        }

        let mut granted_any = false;
        let mut remainders: Vec<(usize, f64)> = Vec::with_capacity(active_indices.len());
        let batch_budget = remaining as f64;
        let mut batch_granted = 0_u64;

        for &idx in &active_indices {
            let headroom = (max_rays_per_tile - rays[idx]) as u64;
            let ideal = batch_budget * (scores[idx] / weight_sum);
            let floor_add = (ideal.floor() as u64)
                .min(headroom)
                .min(remaining - batch_granted);
            if floor_add > 0 {
                rays[idx] += floor_add as u32;
                batch_granted += floor_add;
                granted_any = true;
            }
            if rays[idx] < max_rays_per_tile {
                remainders.push((idx, ideal - ideal.floor()));
            }
        }
        remaining -= batch_granted;

        if remaining > 0 {
            // Deterministic tie-break: higher fractional remainder first, then higher score, then lower tile_id.
            remainders.sort_by(|a, b| {
                b.1.total_cmp(&a.1)
                    .then_with(|| scores[b.0].total_cmp(&scores[a.0]))
                    .then_with(|| tiles[a.0].tile_id.cmp(&tiles[b.0].tile_id))
            });
            for (idx, _) in remainders {
                if remaining == 0 {
                    break;
                }
                if rays[idx] < max_rays_per_tile {
                    rays[idx] += 1;
                    remaining -= 1;
                    granted_any = true;
                }
            }
        }
        if !granted_any {
            break;
        }
    }

    let mut total_allocated_rays = 0_u64;
    let mut observed_min = u32::MAX;
    let mut observed_max = 0_u32;
    let mut allocations = Vec::with_capacity(tiles.len());

    for ((tile, &allocated_rays), &score) in tiles.iter().zip(rays.iter()).zip(scores.iter()) {
        total_allocated_rays += allocated_rays as u64;
        observed_min = observed_min.min(allocated_rays);
        observed_max = observed_max.max(allocated_rays);
        let mega_light_candidates = tile.cluster_light_count.min(match tile.material_class {
            PsrMaterialClass::HolographicCardFoil | PsrMaterialClass::RefractiveFishnetHosiery => {
                32
            }
            PsrMaterialClass::Metal | PsrMaterialClass::AlphaMaskedSheerHosiery => 24,
            PsrMaterialClass::Dielectric => 16,
        });
        allocations.push(VrptTileAllocation {
            tile_id: tile.tile_id,
            base_rays: min_rays_per_tile,
            allocated_rays,
            priority_score: score as f32,
            mega_light_candidates,
        });
    }

    let hero_to_smooth_ratio = if observed_min > 0 {
        (observed_max as f32) / (observed_min as f32)
    } else {
        0.0
    };

    Ok(VrptFrameBudget {
        total_ray_budget,
        total_allocated_rays,
        exact_conservation_ok: total_allocated_rays == total_ray_budget,
        min_rays_per_tile: observed_min,
        max_rays_per_tile: observed_max,
        hero_to_smooth_ratio,
        visible_skinned_clusters,
        allocations,
    })
}
