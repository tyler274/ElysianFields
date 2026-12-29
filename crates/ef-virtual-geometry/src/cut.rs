//! Screen-space error DAG cut selection, frustum testing, and backface normal-cone culling.

use serde::{Deserialize, Serialize};

use crate::{
    VirtualGeometryError,
    dag::{BoundingSphere, MeshletDag, NormalCone},
};

/// Default maximum screen-space error threshold in pixels.
pub const DEFAULT_MAX_SSE_PX: f32 = 1.0;

const EPS: f32 = 1.0e-6;
const FNV_OFFSET_BASIS: u64 = ef_core::digest::FNV1A_OFFSET_BASIS_64;
const FNV_PRIME: u64 = ef_core::digest::FNV1A_PRIME_64;

/// Inward-facing frustum plane: point `p` is inside when `dot(normal, p) + distance >= 0`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FrustumPlane {
    /// Unit inward plane normal `[x, y, z]`.
    pub normal: [f32; 3],
    /// Signed offset from origin.
    pub distance: f32,
}

impl FrustumPlane {
    fn from_point_and_normal(point: [f32; 3], raw_normal: [f32; 3]) -> Self {
        let len = (raw_normal[0] * raw_normal[0]
            + raw_normal[1] * raw_normal[1]
            + raw_normal[2] * raw_normal[2])
            .sqrt()
            .max(EPS);
        let normal = [
            raw_normal[0] / len,
            raw_normal[1] / len,
            raw_normal[2] / len,
        ];
        let distance = -(normal[0] * point[0] + normal[1] * point[1] + normal[2] * point[2]);
        Self { normal, distance }
    }

    /// Signed distance from `point` to the plane (positive inside the frustum).
    #[must_use]
    pub fn signed_distance(&self, point: [f32; 3]) -> f32 {
        self.normal[0] * point[0]
            + self.normal[1] * point[1]
            + self.normal[2] * point[2]
            + self.distance
    }
}

/// Perspective camera parameters for deterministic LOD cut selection and culling.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraView {
    /// Camera world-space position.
    pub position: [f32; 3],
    /// Camera look direction (normalized internally).
    pub forward: [f32; 3],
    /// Camera up hint (orthogonalized internally).
    pub up: [f32; 3],
    /// Vertical field of view in radians (`0 < fov < pi`).
    pub fov_y_radians: f32,
    /// Viewport width / height aspect ratio (`> 0`).
    pub aspect_ratio: f32,
    /// Viewport height in pixels (`> 0`).
    pub viewport_height_px: u32,
    /// Near clipping plane distance (`> 0`).
    pub near_plane: f32,
    /// Far clipping plane distance (`> near_plane`).
    pub far_plane: f32,
}

impl Default for CameraView {
    fn default() -> Self {
        Self {
            position: [0.0, 12.0, -28.0],
            forward: [0.0, -0.35, 0.9367],
            up: [0.0, 1.0, 0.0],
            fov_y_radians: core::f32::consts::FRAC_PI_3,
            aspect_ratio: 16.0 / 9.0,
            viewport_height_px: 1080,
            near_plane: 0.1,
            far_plane: 1000.0,
        }
    }
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: [f32; 3]) -> Option<[f32; 3]> {
    let len = dot3(v, v).sqrt();
    if !len.is_finite() || len <= EPS {
        None
    } else {
        Some([v[0] / len, v[1] / len, v[2] / len])
    }
}

impl CameraView {
    /// Validate camera finiteness, ranges, and non-degenerate orthonormal basis.
    pub fn validate(&self) -> Result<(), VirtualGeometryError> {
        if !self.position.iter().all(|v| v.is_finite())
            || !self.forward.iter().all(|v| v.is_finite())
            || !self.up.iter().all(|v| v.is_finite())
            || !self.fov_y_radians.is_finite()
            || !self.aspect_ratio.is_finite()
            || !self.near_plane.is_finite()
            || !self.far_plane.is_finite()
        {
            return Err(VirtualGeometryError::NonFiniteValue("camera view"));
        }
        if self.fov_y_radians <= 0.0 || self.fov_y_radians >= core::f32::consts::PI {
            return Err(VirtualGeometryError::InvalidInput(
                "camera fov_y_radians must be strictly in (0, pi)",
            ));
        }
        if self.aspect_ratio <= 0.0 || self.viewport_height_px == 0 {
            return Err(VirtualGeometryError::InvalidInput(
                "camera aspect_ratio and viewport_height_px must be positive",
            ));
        }
        if self.near_plane <= 0.0 || self.far_plane <= self.near_plane {
            return Err(VirtualGeometryError::InvalidInput(
                "camera requires 0 < near_plane < far_plane",
            ));
        }
        let fwd = normalize3(self.forward).ok_or(VirtualGeometryError::InvalidInput(
            "degenerate camera forward",
        ))?;
        let right = cross3(fwd, self.up);
        normalize3(right).ok_or(VirtualGeometryError::InvalidInput(
            "camera forward and up are collinear",
        ))?;
        Ok(())
    }

    /// Compute the six inward-facing frustum planes `[near, far, left, right, bottom, top]`.
    pub fn frustum_planes(&self) -> Result<[FrustumPlane; 6], VirtualGeometryError> {
        self.validate()?;
        let fwd = normalize3(self.forward).ok_or(VirtualGeometryError::InvalidInput(
            "degenerate camera forward",
        ))?;
        let right = normalize3(cross3(fwd, self.up))
            .ok_or(VirtualGeometryError::InvalidInput("collinear camera basis"))?;
        let up = cross3(right, fwd);

        let tan_half_y = (self.fov_y_radians * 0.5).tan();
        let tan_half_x = tan_half_y * self.aspect_ratio;

        let near_pt = [
            self.position[0] + fwd[0] * self.near_plane,
            self.position[1] + fwd[1] * self.near_plane,
            self.position[2] + fwd[2] * self.near_plane,
        ];
        let far_pt = [
            self.position[0] + fwd[0] * self.far_plane,
            self.position[1] + fwd[1] * self.far_plane,
            self.position[2] + fwd[2] * self.far_plane,
        ];

        let left_n = [
            fwd[0] * tan_half_x + right[0],
            fwd[1] * tan_half_x + right[1],
            fwd[2] * tan_half_x + right[2],
        ];
        let right_n = [
            fwd[0] * tan_half_x - right[0],
            fwd[1] * tan_half_x - right[1],
            fwd[2] * tan_half_x - right[2],
        ];
        let bottom_n = [
            fwd[0] * tan_half_y + up[0],
            fwd[1] * tan_half_y + up[1],
            fwd[2] * tan_half_y + up[2],
        ];
        let top_n = [
            fwd[0] * tan_half_y - up[0],
            fwd[1] * tan_half_y - up[1],
            fwd[2] * tan_half_y - up[2],
        ];

        Ok([
            FrustumPlane::from_point_and_normal(near_pt, fwd),
            FrustumPlane::from_point_and_normal(far_pt, [-fwd[0], -fwd[1], -fwd[2]]),
            FrustumPlane::from_point_and_normal(self.position, left_n),
            FrustumPlane::from_point_and_normal(self.position, right_n),
            FrustumPlane::from_point_and_normal(self.position, bottom_n),
            FrustumPlane::from_point_and_normal(self.position, top_n),
        ])
    }

    /// Compute projected screen-space error in pixels for a world error and bounding sphere.
    #[must_use]
    pub fn projected_error_px(&self, error_world: f32, bounds: &BoundingSphere) -> f32 {
        if !error_world.is_finite()
            || error_world <= 0.0
            || !self.near_plane.is_finite()
            || self.near_plane <= 0.0
            || !self.fov_y_radians.is_finite()
        {
            return 0.0;
        }
        let raw_dist = bounds.distance_to_point(self.position) - bounds.radius;
        if !raw_dist.is_finite() {
            return 0.0;
        }
        let dist = raw_dist.max(self.near_plane);
        let tan_half_y = (self.fov_y_radians * 0.5).tan().max(EPS);
        let proj_factor = (self.viewport_height_px as f32) / (2.0 * tan_half_y);
        let result = error_world * proj_factor / dist;
        if result.is_finite() { result } else { 0.0 }
    }
}

/// Statistics collected while selecting and culling a DAG cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutCullStats {
    /// Total clusters evaluated in the DAG.
    pub total_evaluated: usize,
    /// Clusters surviving frustum and backface normal-cone culling.
    pub selected_count: usize,
    /// Clusters in the uncut partition culled by the camera frustum.
    pub culled_frustum: usize,
    /// Clusters in the uncut partition culled by their backface normal cone.
    pub culled_backface: usize,
}

/// Result of deterministic LOD cut selection over a [`MeshletDag`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LodCutResult {
    /// Mutually exclusive, gap-free cluster IDs selected before visibility culling (sorted).
    pub uncut_cluster_ids: Vec<u32>,
    /// Visible cluster IDs surviving frustum and backface normal-cone culling (sorted).
    pub visible_cluster_ids: Vec<u32>,
    /// Maximum projected screen-space error observed among `uncut_cluster_ids`.
    pub max_selected_sse_px: f32,
    /// Requested screen-space error threshold in pixels.
    pub max_sse_px: f32,
    /// Per-cut culling statistics.
    pub stats: CutCullStats,
    /// Deterministic FNV-1a digest of the selected cut and visible set.
    pub cut_digest: u64,
}

/// Return `true` if `sphere` intersects or lies inside all six frustum planes.
#[must_use]
pub fn is_sphere_in_frustum(planes: &[FrustumPlane; 6], sphere: &BoundingSphere) -> bool {
    planes
        .iter()
        .all(|p| p.signed_distance(sphere.center) >= -sphere.radius)
}

/// Conservative backface cluster normal-cone test.
///
/// Returns `true` only when every triangle normal inside `cone` is guaranteed backfacing
/// from `cam_pos` at every point inside `sphere`.
#[must_use]
pub fn is_cone_backfacing(cam_pos: [f32; 3], sphere: &BoundingSphere, cone: &NormalCone) -> bool {
    if !cone.is_cullable() {
        return false;
    }
    let to_center = [
        sphere.center[0] - cam_pos[0],
        sphere.center[1] - cam_pos[1],
        sphere.center[2] - cam_pos[2],
    ];
    let dist = dot3(to_center, to_center).sqrt();
    if !dist.is_finite() || dist <= sphere.radius {
        return false;
    }
    let projected = dot3(to_center, cone.axis);
    let threshold = cone.cutoff * dist + sphere.radius * (1.0 + cone.cutoff);
    projected > threshold
}

fn compute_cut_digest(uncut: &[u32], visible: &[u32]) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    for &id in uncut {
        h ^= u64::from(id);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h ^= 0xFF;
    h = h.wrapping_mul(FNV_PRIME);
    for &id in visible {
        h ^= u64::from(id);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

/// Select a deterministic, mutually exclusive, gap-free LOD cut where every non-leaf cluster
/// satisfies `projected_error_px <= max_sse_px`, then cull by camera frustum and normal cone.
pub fn select_lod_cut(
    dag: &MeshletDag,
    camera: &CameraView,
    max_sse_px: f32,
) -> Result<LodCutResult, VirtualGeometryError> {
    dag.validate_dag()?;
    let planes = camera.frustum_planes()?;
    if !max_sse_px.is_finite() || max_sse_px <= 0.0 {
        return Err(VirtualGeometryError::InvalidInput(
            "max_sse_px must be finite and positive",
        ));
    }

    let mut uncut_cluster_ids = Vec::new();
    let mut visible_cluster_ids = Vec::new();
    let mut max_selected_sse_px = 0.0_f32;
    let mut culled_frustum = 0_usize;
    let mut culled_backface = 0_usize;

    // Monotonic cut test: parent decision uses the exact (parent_error, parent_bounds) stored on
    // each child, guaranteeing every leaf-to-root path selects exactly one node.
    for cluster in &dag.clusters {
        let self_sse = camera.projected_error_px(cluster.error, &cluster.bounds);
        let self_ok = cluster.lod_level == 0 || self_sse <= max_sse_px;
        let parent_too_coarse = match cluster.parent_error {
            None => true,
            Some(pe) => camera.projected_error_px(pe, &cluster.parent_bounds) > max_sse_px,
        };
        if self_ok && parent_too_coarse {
            uncut_cluster_ids.push(cluster.id);
            max_selected_sse_px = max_selected_sse_px.max(self_sse);
            if !is_sphere_in_frustum(&planes, &cluster.bounds) {
                culled_frustum += 1;
            } else if is_cone_backfacing(camera.position, &cluster.bounds, &cluster.normal_cone) {
                culled_backface += 1;
            } else {
                visible_cluster_ids.push(cluster.id);
            }
        }
    }

    uncut_cluster_ids.sort_by_key(|&id| (dag.clusters[id as usize].lod_level, id));
    visible_cluster_ids.sort_by_key(|&id| (dag.clusters[id as usize].lod_level, id));
    let cut_digest = compute_cut_digest(&uncut_cluster_ids, &visible_cluster_ids);

    Ok(LodCutResult {
        stats: CutCullStats {
            total_evaluated: dag.clusters.len(),
            selected_count: visible_cluster_ids.len(),
            culled_frustum,
            culled_backface,
        },
        uncut_cluster_ids,
        visible_cluster_ids,
        max_selected_sse_px,
        max_sse_px,
        cut_digest,
    })
}
