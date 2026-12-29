//! Distance voxel proxy and zero-KV-cache `TTB-DVSM` far-field fallback bridge.

use ef_neural_render_frontier::{BakedFastWeightMlp, DvsmRadianceSample, evaluate_dvsm_view};
use serde::{Deserialize, Serialize};

use crate::{VirtualGeometryError, cut::CameraView, dag::MeshletDag};

/// Distance and screen-space-error thresholds governing far-field representation switching.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FarFieldThreshold {
    /// Distance at or beyond which clusters switch to a voxel proxy.
    pub voxel_distance: f32,
    /// Distance at or beyond which clusters switch to a `TTB-DVSM` fast-weight evaluation.
    pub dvsm_distance: f32,
    /// Screen-space error threshold below which clusters switch to a voxel proxy.
    pub voxel_sse_px: f32,
    /// Screen-space error threshold below which clusters switch to a `TTB-DVSM` evaluation.
    pub dvsm_sse_px: f32,
    /// World-space voxel cell size used for quantized proxy descriptors.
    pub voxel_cell_size: f32,
}

impl Default for FarFieldThreshold {
    fn default() -> Self {
        Self {
            voxel_distance: 120.0,
            dvsm_distance: 300.0,
            voxel_sse_px: 0.5,
            dvsm_sse_px: 0.25,
            voxel_cell_size: 2.0,
        }
    }
}

impl FarFieldThreshold {
    /// Validate monotonic positive far-field switching thresholds.
    pub fn validate(&self) -> Result<(), VirtualGeometryError> {
        if !self.voxel_distance.is_finite()
            || !self.dvsm_distance.is_finite()
            || !self.voxel_sse_px.is_finite()
            || !self.dvsm_sse_px.is_finite()
            || !self.voxel_cell_size.is_finite()
        {
            return Err(VirtualGeometryError::NonFiniteValue("far-field threshold"));
        }
        if self.voxel_distance <= 0.0 || self.dvsm_distance < self.voxel_distance {
            return Err(VirtualGeometryError::InvalidInput(
                "far-field requires 0 < voxel_distance <= dvsm_distance",
            ));
        }
        if self.dvsm_sse_px <= 0.0 || self.voxel_sse_px < self.dvsm_sse_px {
            return Err(VirtualGeometryError::InvalidInput(
                "far-field requires 0 < dvsm_sse_px <= voxel_sse_px",
            ));
        }
        if self.voxel_cell_size <= 0.0 {
            return Err(VirtualGeometryError::InvalidInput(
                "voxel_cell_size must be positive",
            ));
        }
        Ok(())
    }
}

/// Representation tier assigned to a cluster in the active cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FarFieldMode {
    /// Full resident meshlet geometry rasterization.
    GeometryMeshlet,
    /// Quantized coarse voxel proxy.
    VoxelProxy,
    /// Zero-KV-cache `TTB-DVSM` `O(1)` fast-weight novel-view evaluation.
    DvsmFastWeight,
}

/// Quantized voxel proxy descriptor for mid-far-field clusters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VoxelProxyDescriptor {
    /// Source cluster ID.
    pub cluster_id: u32,
    /// Integer voxel cell coordinate `[x, y, z]`.
    pub cell_origin: [i32; 3],
    /// Voxel edge length in world units.
    pub cell_size: f32,
    /// Bounding radius enclosed by the proxy cell.
    pub occupancy_radius: f32,
}

/// Zero-KV-cache `TTB-DVSM` fast-weight fallback evaluation descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DvsmFallbackDescriptor {
    /// Source cluster ID.
    pub cluster_id: u32,
    /// Stable baked fast-weight scene identifier.
    pub scene_id: String,
    /// Deterministic fast-weight parameter digest.
    pub parameter_digest: u64,
    /// Verified KV-cache footprint (always `0`).
    pub kv_cache_bytes: usize,
    /// `O(1)` multiply-add FLOP count per evaluated ray.
    pub flops_per_ray: usize,
    /// Evaluated RGB radiance and density sample.
    pub sample: DvsmRadianceSample,
}

/// Far-field routing decision for one cluster in the active LOD cut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FarFieldClusterAssignment {
    /// Source cluster ID.
    pub cluster_id: u32,
    /// Euclidean distance from camera to cluster bounding-sphere center.
    pub distance: f32,
    /// Projected screen-space error of the cluster in pixels.
    pub projected_sse_px: f32,
    /// Selected representation tier.
    pub mode: FarFieldMode,
    /// Present when `mode == FarFieldMode::VoxelProxy`.
    pub voxel_proxy: Option<VoxelProxyDescriptor>,
    /// Present when `mode == FarFieldMode::DvsmFastWeight`.
    pub dvsm_eval: Option<DvsmFallbackDescriptor>,
}

/// Complete far-field fallback plan for one active LOD cut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FarFieldPlan {
    /// Clusters remaining as full geometry meshlets.
    pub meshlet_count: usize,
    /// Clusters switched to voxel proxies.
    pub voxel_count: usize,
    /// Clusters switched to `TTB-DVSM` fast-weight evaluation.
    pub dvsm_count: usize,
    /// Total verified KV-cache footprint across all `TTB-DVSM` descriptors (must be `0`).
    pub kv_cache_bytes: usize,
    /// Per-cluster routing assignments ordered identically to input `cut_ids`.
    pub assignments: Vec<FarFieldClusterAssignment>,
}

/// Classify each cluster in `cut_ids` into geometry meshlet, voxel proxy, or zero-KV-cache
/// `TTB-DVSM` fast-weight evaluation based on distance and screen-space error.
pub fn build_far_field_plan(
    dag: &MeshletDag,
    camera: &CameraView,
    cut_ids: &[u32],
    threshold: &FarFieldThreshold,
    dvsm_mlp: &BakedFastWeightMlp,
) -> Result<FarFieldPlan, VirtualGeometryError> {
    dag.validate_dag()?;
    camera.validate()?;
    threshold.validate()?;
    if dvsm_mlp.kv_cache_bytes() != 0 {
        return Err(VirtualGeometryError::KvCacheForbidden {
            observed_bytes: dvsm_mlp.kv_cache_bytes(),
        });
    }

    let mut meshlet_count = 0_usize;
    let mut voxel_count = 0_usize;
    let mut dvsm_count = 0_usize;
    let mut assignments = Vec::with_capacity(cut_ids.len());

    for &cid in cut_ids {
        let cluster = dag
            .clusters
            .get(cid as usize)
            .ok_or(VirtualGeometryError::InvalidInput(
                "cut cluster id out of bounds",
            ))?;
        let distance = cluster.bounds.distance_to_point(camera.position);
        let projected_sse_px = camera.projected_error_px(cluster.error, &cluster.bounds);
        // Leaf clusters with error == 0.0 stay distance-gated unless coarser LOD triggers SSE.
        let use_sse = cluster.lod_level > 0 && projected_sse_px > 0.0;

        let mode = if distance >= threshold.dvsm_distance
            || (use_sse && projected_sse_px <= threshold.dvsm_sse_px)
        {
            FarFieldMode::DvsmFastWeight
        } else if distance >= threshold.voxel_distance
            || (use_sse && projected_sse_px <= threshold.voxel_sse_px)
        {
            FarFieldMode::VoxelProxy
        } else {
            FarFieldMode::GeometryMeshlet
        };

        let (voxel_proxy, dvsm_eval) = match mode {
            FarFieldMode::GeometryMeshlet => {
                meshlet_count += 1;
                (None, None)
            }
            FarFieldMode::VoxelProxy => {
                voxel_count += 1;
                let cell_origin = [
                    finite_voxel_coord(cluster.bounds.center[0], threshold.voxel_cell_size),
                    finite_voxel_coord(cluster.bounds.center[1], threshold.voxel_cell_size),
                    finite_voxel_coord(cluster.bounds.center[2], threshold.voxel_cell_size),
                ];
                (
                    Some(VoxelProxyDescriptor {
                        cluster_id: cid,
                        cell_origin,
                        cell_size: threshold.voxel_cell_size,
                        occupancy_radius: cluster.bounds.radius,
                    }),
                    None,
                )
            }
            FarFieldMode::DvsmFastWeight => {
                dvsm_count += 1;
                let dir = [
                    cluster.bounds.center[0] - camera.position[0],
                    cluster.bounds.center[1] - camera.position[1],
                    cluster.bounds.center[2] - camera.position[2],
                ];
                let ray_dir = if dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2] > 1.0e-8 {
                    dir
                } else {
                    camera.forward
                };
                let sample = evaluate_dvsm_view(dvsm_mlp, camera.position, ray_dir)?;
                if sample.kv_cache_bytes != 0 {
                    return Err(VirtualGeometryError::KvCacheForbidden {
                        observed_bytes: sample.kv_cache_bytes,
                    });
                }
                (
                    None,
                    Some(DvsmFallbackDescriptor {
                        cluster_id: cid,
                        scene_id: dvsm_mlp.scene_id.clone(),
                        parameter_digest: dvsm_mlp.parameter_digest,
                        kv_cache_bytes: sample.kv_cache_bytes,
                        flops_per_ray: dvsm_mlp.flops_per_ray(),
                        sample,
                    }),
                )
            }
        };

        assignments.push(FarFieldClusterAssignment {
            cluster_id: cid,
            distance,
            projected_sse_px,
            mode,
            voxel_proxy,
            dvsm_eval,
        });
    }

    Ok(FarFieldPlan {
        meshlet_count,
        voxel_count,
        dvsm_count,
        kv_cache_bytes: 0,
        assignments,
    })
}

fn finite_voxel_coord(coord: f32, cell_size: f32) -> i32 {
    if !coord.is_finite() || !cell_size.is_finite() || cell_size <= 0.0 {
        return 0;
    }
    let scaled = coord / cell_size;
    if scaled.is_finite() {
        scaled.floor().clamp(i32::MIN as f32, i32::MAX as f32) as i32
    } else if scaled.is_sign_negative() {
        i32::MIN
    } else {
        i32::MAX
    }
}
