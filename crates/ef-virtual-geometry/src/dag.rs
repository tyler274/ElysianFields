//! Hierarchical meshlet DAG builder with cluster bounds, normal cones, and monotonic error.

use ef_render_pathtrace::{Aabb, Vec3};
use serde::{Deserialize, Serialize};

use crate::VirtualGeometryError;

/// Minimum triangle count permitted in a non-tail meshlet cluster.
pub const MIN_CLUSTER_TRIS: usize = 64;
/// Maximum triangle count permitted in any meshlet cluster.
pub const MAX_CLUSTER_TRIS: usize = 128;
/// Maximum hierarchical DAG depth permitted during bottom-up clustering.
pub const MAX_DAG_LEVELS: usize = 16;

const GROUP_FAN_IN: usize = 4;
const EPS: f32 = 1.0e-6;
const CONE_UNCULLABLE_CUTOFF: f32 = 1.0;
const FNV_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01B3;

/// Bounding sphere enclosing a cluster or cluster group in object/world space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundingSphere {
    /// Sphere center `[x, y, z]`.
    pub center: [f32; 3],
    /// Non-negative finite sphere radius.
    pub radius: f32,
}

impl BoundingSphere {
    /// Validate that center coordinates and radius are finite and radius is non-negative.
    pub fn validate(&self) -> Result<(), VirtualGeometryError> {
        if !self.center.iter().all(|v| v.is_finite()) || !self.radius.is_finite() {
            return Err(VirtualGeometryError::NonFiniteValue("bounding sphere"));
        }
        if self.radius < 0.0 {
            return Err(VirtualGeometryError::InvalidInput(
                "bounding sphere radius must be non-negative",
            ));
        }
        Ok(())
    }

    /// Compute a conservative bounding sphere enclosing a non-empty point cloud.
    pub fn from_points(points: &[[f32; 3]]) -> Result<Self, VirtualGeometryError> {
        if points.is_empty() {
            return Err(VirtualGeometryError::InvalidInput(
                "cannot compute bounding sphere from empty points",
            ));
        }
        let mut min_p = [f32::INFINITY; 3];
        let mut max_p = [f32::NEG_INFINITY; 3];
        for p in points {
            if !p.iter().all(|v| v.is_finite()) {
                return Err(VirtualGeometryError::NonFiniteValue("mesh vertex position"));
            }
            for i in 0..3 {
                min_p[i] = min_p[i].min(p[i]);
                max_p[i] = max_p[i].max(p[i]);
            }
        }
        let center = [
            0.5 * (min_p[0] + max_p[0]),
            0.5 * (min_p[1] + max_p[1]),
            0.5 * (min_p[2] + max_p[2]),
        ];
        let mut max_r2 = 0.0_f32;
        for p in points {
            let dx = p[0] - center[0];
            let dy = p[1] - center[1];
            let dz = p[2] - center[2];
            max_r2 = max_r2.max(dx * dx + dy * dy + dz * dz);
        }
        let sphere = Self {
            center,
            radius: max_r2.sqrt(),
        };
        sphere.validate()?;
        Ok(sphere)
    }

    /// Compute the smallest sphere enclosing two spheres along their joining axis.
    #[must_use]
    pub fn enclosing_pair(a: Self, b: Self) -> Self {
        let dx = b.center[0] - a.center[0];
        let dy = b.center[1] - a.center[1];
        let dz = b.center[2] - a.center[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist + b.radius <= a.radius {
            return a;
        }
        if dist + a.radius <= b.radius {
            return b;
        }
        if dist <= EPS {
            return Self {
                center: a.center,
                radius: a.radius.max(b.radius),
            };
        }
        let new_radius = 0.5 * (dist + a.radius + b.radius);
        let t = (new_radius - a.radius) / dist;
        Self {
            center: [
                a.center[0] + dx * t,
                a.center[1] + dy * t,
                a.center[2] + dz * t,
            ],
            radius: new_radius,
        }
    }

    /// Compute a sphere enclosing all provided spheres.
    pub fn enclosing_all(spheres: &[Self]) -> Result<Self, VirtualGeometryError> {
        let Some((first, rest)) = spheres.split_first() else {
            return Err(VirtualGeometryError::InvalidInput(
                "cannot enclose empty sphere list",
            ));
        };
        first.validate()?;
        let mut acc = *first;
        for s in rest {
            s.validate()?;
            acc = Self::enclosing_pair(acc, *s);
        }
        Ok(acc)
    }

    /// Check whether `other` lies inside `self` within tolerance `eps`.
    #[must_use]
    pub fn contains_sphere(&self, other: &Self, eps: f32) -> bool {
        let dx = other.center[0] - self.center[0];
        let dy = other.center[1] - self.center[1];
        let dz = other.center[2] - self.center[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        dist + other.radius <= self.radius + eps
    }

    /// Euclidean distance between sphere center and `point`.
    #[must_use]
    pub fn distance_to_point(&self, point: [f32; 3]) -> f32 {
        let dx = self.center[0] - point[0];
        let dy = self.center[1] - point[1];
        let dz = self.center[2] - point[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

/// Conservative backface normal cone for cluster-level culling.
///
/// A cluster is guaranteed completely backfacing from camera `C` when `cutoff < 1.0` and
/// `dot(center - C, axis) > cutoff * |center - C| + radius * (1.0 + cutoff)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalCone {
    /// Unit average outward normal axis `[x, y, z]`.
    pub axis: [f32; 3],
    /// Sine of the half-angle enclosing all cluster normals (`0.0..=1.0`; `1.0` disables culling).
    pub cutoff: f32,
}

impl NormalCone {
    /// Construct an uncullable cone covering the full sphere of directions.
    #[must_use]
    pub const fn uncullable() -> Self {
        Self {
            axis: [0.0, 1.0, 0.0],
            cutoff: CONE_UNCULLABLE_CUTOFF,
        }
    }

    /// Whether this cone can safely backface-cull its cluster.
    #[must_use]
    pub fn is_cullable(&self) -> bool {
        self.cutoff < 0.999
    }

    /// Validate unit axis and cutoff range.
    pub fn validate(&self) -> Result<(), VirtualGeometryError> {
        if !self.axis.iter().all(|v| v.is_finite()) || !self.cutoff.is_finite() {
            return Err(VirtualGeometryError::NonFiniteValue("normal cone"));
        }
        if !(0.0..=1.0).contains(&self.cutoff) {
            return Err(VirtualGeometryError::InvalidInput(
                "normal cone cutoff must lie in 0.0..=1.0",
            ));
        }
        let len_sq =
            self.axis[0] * self.axis[0] + self.axis[1] * self.axis[1] + self.axis[2] * self.axis[2];
        if (len_sq - 1.0).abs() > 1.0e-2 {
            return Err(VirtualGeometryError::InvalidInput(
                "normal cone axis must be unit length",
            ));
        }
        Ok(())
    }

    /// Build a conservative normal cone from outward unit triangle normals.
    #[must_use]
    pub fn from_normals(normals: &[[f32; 3]]) -> Self {
        if normals.is_empty() {
            return Self::uncullable();
        }
        let mut sum = [0.0_f32; 3];
        for n in normals {
            sum[0] += n[0];
            sum[1] += n[1];
            sum[2] += n[2];
        }
        let sum_len = (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt();
        if !sum_len.is_finite() || sum_len <= EPS {
            return Self::uncullable();
        }
        let axis = [sum[0] / sum_len, sum[1] / sum_len, sum[2] / sum_len];
        let mut min_dot = 1.0_f32;
        for n in normals {
            let d = (n[0] * axis[0] + n[1] * axis[1] + n[2] * axis[2]).clamp(-1.0, 1.0);
            min_dot = min_dot.min(d);
        }
        if min_dot <= 0.0 {
            return Self {
                axis,
                cutoff: CONE_UNCULLABLE_CUTOFF,
            };
        }
        let sin_theta = (1.0 - min_dot * min_dot).max(0.0).sqrt().clamp(0.0, 1.0);
        Self {
            axis,
            cutoff: sin_theta,
        }
    }

    /// Merge multiple child normal cones conservatively.
    #[must_use]
    pub fn merge(cones: &[Self]) -> Self {
        if cones.is_empty() || cones.iter().any(|c| !c.is_cullable()) {
            return Self::uncullable();
        }
        let mut sum = [0.0_f32; 3];
        for c in cones {
            sum[0] += c.axis[0];
            sum[1] += c.axis[1];
            sum[2] += c.axis[2];
        }
        let len = (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt();
        if !len.is_finite() || len <= EPS {
            return Self::uncullable();
        }
        let axis = [sum[0] / len, sum[1] / len, sum[2] / len];
        let mut max_angle = 0.0_f32;
        for c in cones {
            let dot =
                (c.axis[0] * axis[0] + c.axis[1] * axis[1] + c.axis[2] * axis[2]).clamp(-1.0, 1.0);
            let axis_angle = dot.acos();
            let half_angle = c.cutoff.clamp(0.0, 1.0).asin();
            max_angle = max_angle.max(axis_angle + half_angle);
        }
        if max_angle >= core::f32::consts::FRAC_PI_2 - 1.0e-3 {
            Self {
                axis,
                cutoff: CONE_UNCULLABLE_CUTOFF,
            }
        } else {
            Self {
                axis,
                cutoff: max_angle.sin().clamp(0.0, 1.0),
            }
        }
    }
}

/// Raw triangle mesh input for hierarchical meshlet DAG construction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshInput {
    /// Vertex positions in object space.
    pub vertices: Vec<[f32; 3]>,
    /// Triangle index triplets referencing `vertices`.
    pub indices: Vec<[u32; 3]>,
}

impl MeshInput {
    /// Build a deterministic manifold heightfield grid with `cols * rows * 2` triangles.
    pub fn build_procedural_grid(
        cols: usize,
        rows: usize,
        spacing: f32,
        height_amp: f32,
    ) -> Result<Self, VirtualGeometryError> {
        if cols == 0 || rows == 0 {
            return Err(VirtualGeometryError::InvalidInput(
                "grid dimensions must be non-zero",
            ));
        }
        if !spacing.is_finite() || spacing <= 0.0 || !height_amp.is_finite() || height_amp < 0.0 {
            return Err(VirtualGeometryError::InvalidInput(
                "grid spacing must be positive and height_amp non-negative",
            ));
        }
        let vx = cols + 1;
        let vz = rows + 1;
        let mut vertices = Vec::with_capacity(vx * vz);
        let half_w = 0.5 * (cols as f32) * spacing;
        let half_d = 0.5 * (rows as f32) * spacing;
        for z in 0..vz {
            for x in 0..vx {
                let fx = x as f32 * spacing - half_w;
                let fz = z as f32 * spacing - half_d;
                let fy = height_amp * ((fx * 0.35).sin() * (fz * 0.35).cos());
                vertices.push([fx, fy, fz]);
            }
        }
        let mut indices = Vec::with_capacity(cols * rows * 2);
        for z in 0..rows {
            for x in 0..cols {
                let i00 = (z * vx + x) as u32;
                let i10 = (z * vx + x + 1) as u32;
                let i01 = ((z + 1) * vx + x) as u32;
                let i11 = ((z + 1) * vx + x + 1) as u32;
                // Upward-facing (+Y) CCW winding.
                indices.push([i00, i01, i10]);
                indices.push([i10, i01, i11]);
            }
        }
        Ok(Self { vertices, indices })
    }
}

/// One node in the hierarchical meshlet DAG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClusterNode {
    /// Dense node identifier equal to its index in `MeshletDag::clusters`.
    pub id: u32,
    /// Detail level (`0` = finest leaf meshlets, increasing toward root).
    pub lod_level: u32,
    /// Group identifier shared by siblings simplified into the same parent cluster.
    pub group_id: u32,
    /// Triangle count represented by this cluster (`64..=128`, unless `is_tail_cluster`).
    pub triangle_count: u32,
    /// Explicit flag allowing a single `< 64`-triangle leaf cluster when input mesh has `< 64` tris.
    pub is_tail_cluster: bool,
    /// Cluster bounding sphere.
    pub bounds: BoundingSphere,
    /// Parent group bounding sphere (equals `bounds` for root nodes).
    pub parent_bounds: BoundingSphere,
    /// Conservative backface normal cone.
    pub normal_cone: NormalCone,
    /// Geometric simplification error of this cluster (`0.0` at LOD 0).
    pub error: f32,
    /// Uniform parent simplification error across sibling group (`None` for root clusters).
    pub parent_error: Option<f32>,
    /// Child cluster IDs from the immediately finer LOD level.
    pub child_ids: Vec<u32>,
    /// Parent cluster IDs from the immediately coarser LOD level.
    pub parent_ids: Vec<u32>,
}

/// Validated hierarchical meshlet directed acyclic graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshletDag {
    /// Stable asset name.
    pub name: String,
    /// Total number of LOD levels present (`1..=MAX_DAG_LEVELS`).
    pub level_count: u32,
    /// Root cluster IDs at the coarsest LOD level.
    pub root_ids: Vec<u32>,
    /// Leaf cluster IDs at LOD 0.
    pub leaf_ids: Vec<u32>,
    /// Dense cluster storage indexed by `ClusterNode::id`.
    pub clusters: Vec<ClusterNode>,
    /// Deterministic FNV-1a digest of DAG topology and bounds.
    pub digest: u64,
}

#[derive(Clone, Copy)]
struct TriMeta {
    index: usize,
    centroid: [f32; 3],
    normal: [f32; 3],
    morton: u64,
}

fn expand_bits_21(v: u32) -> u64 {
    let mut x = u64::from(v & 0x001F_FFFF);
    x = (x | (x << 32)) & 0x001F_0000_0000_FFFF;
    x = (x | (x << 16)) & 0x001F_0000_FF00_00FF;
    x = (x | (x << 8)) & 0x100F_00F0_0F00_F00F;
    x = (x | (x << 4)) & 0x10C3_0C30_C30C_30C3;
    x = (x | (x << 2)) & 0x1249_2492_4924_9249;
    x
}

fn morton_3d(x: u32, y: u32, z: u32) -> u64 {
    (expand_bits_21(x) << 2) | (expand_bits_21(y) << 1) | expand_bits_21(z)
}

fn quantize_coord(v: f32, lo: f32, hi: f32) -> u32 {
    let span = (hi - lo).max(EPS);
    let t = ((v - lo) / span).clamp(0.0, 1.0);
    (t * ((1_u32 << 20) as f32)) as u32
}

fn fnv1a_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn compute_dag_digest(clusters: &[ClusterNode], level_count: u32) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    h = fnv1a_bytes(h, &level_count.to_le_bytes());
    h = fnv1a_bytes(h, &(clusters.len() as u64).to_le_bytes());
    for c in clusters {
        h = fnv1a_bytes(h, &c.id.to_le_bytes());
        h = fnv1a_bytes(h, &c.lod_level.to_le_bytes());
        h = fnv1a_bytes(h, &c.group_id.to_le_bytes());
        h = fnv1a_bytes(h, &c.triangle_count.to_le_bytes());
        h = fnv1a_bytes(h, &[u8::from(c.is_tail_cluster)]);
        for v in c.bounds.center {
            h = fnv1a_bytes(h, &v.to_bits().to_le_bytes());
        }
        h = fnv1a_bytes(h, &c.bounds.radius.to_bits().to_le_bytes());
        h = fnv1a_bytes(h, &c.error.to_bits().to_le_bytes());
        match c.parent_error {
            Some(pe) => {
                h = fnv1a_bytes(h, &[1]);
                h = fnv1a_bytes(h, &pe.to_bits().to_le_bytes());
            }
            None => {
                h = fnv1a_bytes(h, &[0]);
            }
        }
        for &child in &c.child_ids {
            h = fnv1a_bytes(h, &child.to_le_bytes());
        }
    }
    h
}

/// Partition `total` into balanced chunks in `MIN_CLUSTER_TRIS..=MAX_CLUSTER_TRIS` whenever
/// `total >= MIN_CLUSTER_TRIS`, or one tail chunk otherwise.
fn balanced_chunk_sizes(total: usize) -> Vec<usize> {
    if total < MIN_CLUSTER_TRIS {
        return vec![total];
    }
    let chunk_count = total.div_ceil(MAX_CLUSTER_TRIS);
    let base = total / chunk_count;
    let rem = total % chunk_count;
    (0..chunk_count)
        .map(|i| base + usize::from(i < rem))
        .collect()
}

fn balanced_group_sizes(total: usize, max_fan_in: usize) -> Vec<usize> {
    if total <= max_fan_in {
        return vec![total];
    }
    let groups = total.div_ceil(max_fan_in);
    let base = total / groups;
    let rem = total % groups;
    (0..groups).map(|i| base + usize::from(i < rem)).collect()
}

impl MeshletDag {
    /// Build and validate a hierarchical meshlet DAG from raw mesh geometry.
    pub fn build(name: impl Into<String>, mesh: &MeshInput) -> Result<Self, VirtualGeometryError> {
        let name = name.into();
        if name.is_empty() {
            return Err(VirtualGeometryError::InvalidInput(
                "dag name must be non-empty",
            ));
        }
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            return Err(VirtualGeometryError::InvalidInput(
                "mesh must contain at least one vertex and one triangle",
            ));
        }
        for v in &mesh.vertices {
            if !v.iter().all(|c| c.is_finite()) {
                return Err(VirtualGeometryError::NonFiniteValue("mesh vertex"));
            }
        }

        let mut aabb = Aabb::EMPTY;
        let mut raw_tris = Vec::with_capacity(mesh.indices.len());
        for (tri_idx, &tri) in mesh.indices.iter().enumerate() {
            let v0 =
                mesh.vertices
                    .get(tri[0] as usize)
                    .ok_or(VirtualGeometryError::InvalidInput(
                        "triangle index out of range",
                    ))?;
            let v1 =
                mesh.vertices
                    .get(tri[1] as usize)
                    .ok_or(VirtualGeometryError::InvalidInput(
                        "triangle index out of range",
                    ))?;
            let v2 =
                mesh.vertices
                    .get(tri[2] as usize)
                    .ok_or(VirtualGeometryError::InvalidInput(
                        "triangle index out of range",
                    ))?;
            let p0 = Vec3::new(v0[0], v0[1], v0[2]);
            let p1 = Vec3::new(v1[0], v1[1], v1[2]);
            let p2 = Vec3::new(v2[0], v2[1], v2[2]);
            let c = p0.add_vec(p1).add_vec(p2).scale(1.0 / 3.0);
            let centroid = [c.x, c.y, c.z];
            aabb.expand_point(c);

            let n_raw = p1.sub_vec(p0).cross(p2.sub_vec(p0));
            let n_unit = n_raw.normalize();
            let normal = if n_unit.length_sq() > EPS {
                [n_unit.x, n_unit.y, n_unit.z]
            } else {
                [0.0, 1.0, 0.0]
            };
            raw_tris.push(TriMeta {
                index: tri_idx,
                centroid,
                normal,
                morton: 0,
            });
        }

        for t in &mut raw_tris {
            let qx = quantize_coord(t.centroid[0], aabb.min.x, aabb.max.x);
            let qy = quantize_coord(t.centroid[1], aabb.min.y, aabb.max.y);
            let qz = quantize_coord(t.centroid[2], aabb.min.z, aabb.max.z);
            t.morton = morton_3d(qx, qy, qz);
        }
        raw_tris.sort_by_key(|t| (t.morton, t.index));

        // Build LOD 0 leaf clusters.
        let mut clusters: Vec<ClusterNode> = Vec::new();
        let mut current_level_ids: Vec<u32> = Vec::new();
        let mut leaf_ids: Vec<u32> = Vec::new();
        let mut cursor = 0_usize;
        let mut next_group_id = 0_u32;

        for chunk_len in balanced_chunk_sizes(raw_tris.len()) {
            let slice = &raw_tris[cursor..cursor + chunk_len];
            cursor += chunk_len;
            let mut pts = Vec::with_capacity(slice.len() * 3);
            let mut normals = Vec::with_capacity(slice.len());
            for tm in slice {
                let tri = mesh.indices[tm.index];
                pts.push(mesh.vertices[tri[0] as usize]);
                pts.push(mesh.vertices[tri[1] as usize]);
                pts.push(mesh.vertices[tri[2] as usize]);
                normals.push(tm.normal);
            }
            let bounds = BoundingSphere::from_points(&pts)?;
            let cone = NormalCone::from_normals(&normals);
            let id = clusters.len() as u32;
            let is_tail = chunk_len < MIN_CLUSTER_TRIS;
            clusters.push(ClusterNode {
                id,
                lod_level: 0,
                group_id: next_group_id,
                triangle_count: chunk_len as u32,
                is_tail_cluster: is_tail,
                bounds,
                parent_bounds: bounds,
                normal_cone: cone,
                error: 0.0,
                parent_error: None,
                child_ids: Vec::new(),
                parent_ids: Vec::new(),
            });
            current_level_ids.push(id);
            leaf_ids.push(id);
            next_group_id += 1;
        }

        // Build coarser DAG levels bottom-up with monotonic simplification error.
        let mut lod_level = 0_u32;
        while current_level_ids.len() > 1 && ((lod_level + 1) as usize) < MAX_DAG_LEVELS {
            lod_level += 1;
            let mut ordered = current_level_ids.clone();
            ordered.sort_by_key(|&cid| {
                let c = clusters[cid as usize].bounds.center;
                let qx = quantize_coord(c[0], aabb.min.x, aabb.max.x);
                let qy = quantize_coord(c[1], aabb.min.y, aabb.max.y);
                let qz = quantize_coord(c[2], aabb.min.z, aabb.max.z);
                (morton_3d(qx, qy, qz), cid)
            });

            let mut next_level_ids = Vec::new();
            let mut g_cursor = 0_usize;
            for group_len in balanced_group_sizes(ordered.len(), GROUP_FAN_IN) {
                let group_children: Vec<u32> = ordered[g_cursor..g_cursor + group_len].to_vec();
                g_cursor += group_len;
                let child_spheres: Vec<BoundingSphere> = group_children
                    .iter()
                    .map(|&cid| clusters[cid as usize].bounds)
                    .collect();
                let child_cones: Vec<NormalCone> = group_children
                    .iter()
                    .map(|&cid| clusters[cid as usize].normal_cone)
                    .collect();
                let parent_bounds = BoundingSphere::enclosing_all(&child_spheres)?;
                let parent_cone = NormalCone::merge(&child_cones);

                let max_child_error = group_children
                    .iter()
                    .map(|&cid| clusters[cid as usize].error)
                    .fold(0.0_f32, f32::max);
                let total_child_tris: usize = group_children
                    .iter()
                    .map(|&cid| clusters[cid as usize].triangle_count as usize)
                    .sum();
                let parent_tris = (total_child_tris / 2).clamp(MIN_CLUSTER_TRIS, MAX_CLUSTER_TRIS);
                let level_step = (parent_bounds.radius * 0.02 * (lod_level as f32)).max(1.0e-3);
                let parent_error = max_child_error + level_step;

                let parent_id = clusters.len() as u32;
                let gid = next_group_id;
                next_group_id += 1;

                for &cid in &group_children {
                    let child = &mut clusters[cid as usize];
                    child.group_id = gid;
                    child.parent_error = Some(parent_error);
                    child.parent_bounds = parent_bounds;
                    child.parent_ids.push(parent_id);
                }

                clusters.push(ClusterNode {
                    id: parent_id,
                    lod_level,
                    group_id: gid,
                    triangle_count: parent_tris as u32,
                    is_tail_cluster: false,
                    bounds: parent_bounds,
                    parent_bounds,
                    normal_cone: parent_cone,
                    error: parent_error,
                    parent_error: None,
                    child_ids: group_children,
                    parent_ids: Vec::new(),
                });
                next_level_ids.push(parent_id);
            }
            current_level_ids = next_level_ids;
        }

        let level_count = lod_level + 1;
        let digest = compute_dag_digest(&clusters, level_count);
        let dag = Self {
            name,
            level_count,
            root_ids: current_level_ids,
            leaf_ids,
            clusters,
            digest,
        };
        dag.validate_dag()?;
        Ok(dag)
    }

    /// Validate all structural, triangle-count, bounds-containment, and monotonic-error invariants.
    pub fn validate_dag(&self) -> Result<(), VirtualGeometryError> {
        if self.clusters.is_empty() {
            return Err(VirtualGeometryError::DagInvariant("dag has no clusters"));
        }
        if self.level_count == 0 || (self.level_count as usize) > MAX_DAG_LEVELS {
            return Err(VirtualGeometryError::DagInvariant(
                "dag level_count out of bounds",
            ));
        }

        let mut actual_leaves = Vec::new();
        let mut actual_roots = Vec::new();
        let mut max_lod = 0_u32;
        let mut group_meta: std::collections::BTreeMap<u32, (Option<f32>, BoundingSphere)> =
            std::collections::BTreeMap::new();

        for (idx, c) in self.clusters.iter().enumerate() {
            if c.id as usize != idx {
                return Err(VirtualGeometryError::DagInvariant(
                    "cluster id does not match dense index",
                ));
            }
            c.bounds.validate()?;
            c.parent_bounds.validate()?;
            c.normal_cone.validate()?;
            if !c.error.is_finite() || c.error < 0.0 {
                return Err(VirtualGeometryError::DagInvariant(
                    "cluster error must be finite and non-negative",
                ));
            }
            max_lod = max_lod.max(c.lod_level);

            let tri_count = c.triangle_count as usize;
            if c.is_tail_cluster {
                if c.lod_level != 0 || !c.child_ids.is_empty() {
                    return Err(VirtualGeometryError::DagInvariant(
                        "tail cluster flag is only permitted on LOD 0 leaves",
                    ));
                }
                if tri_count == 0 || tri_count >= MIN_CLUSTER_TRIS {
                    return Err(VirtualGeometryError::DagInvariant(
                        "tail cluster triangle count must be in 1..MIN_CLUSTER_TRIS",
                    ));
                }
            } else if !(MIN_CLUSTER_TRIS..=MAX_CLUSTER_TRIS).contains(&tri_count) {
                return Err(VirtualGeometryError::DagInvariant(
                    "cluster triangle count must be within 64..=128",
                ));
            }

            if c.child_ids.is_empty() {
                if c.lod_level != 0 {
                    return Err(VirtualGeometryError::DagInvariant(
                        "non-LOD-0 cluster has no children",
                    ));
                }
                actual_leaves.push(c.id);
            } else {
                for &child_id in &c.child_ids {
                    let child = self
                        .clusters
                        .get(child_id as usize)
                        .ok_or(VirtualGeometryError::DagInvariant("child id out of bounds"))?;
                    if c.lod_level <= child.lod_level {
                        return Err(VirtualGeometryError::DagInvariant(
                            "dag edge is not strictly decreasing in LOD level",
                        ));
                    }
                    if c.error + 1.0e-6 < child.error {
                        return Err(VirtualGeometryError::DagInvariant(
                            "parent simplification error is not monotonic",
                        ));
                    }
                    if !c.bounds.contains_sphere(&child.bounds, 1.0e-3) {
                        return Err(VirtualGeometryError::DagInvariant(
                            "parent bounds do not enclose child bounds",
                        ));
                    }
                    if !child.parent_ids.contains(&c.id) {
                        return Err(VirtualGeometryError::DagInvariant(
                            "missing reciprocal parent link",
                        ));
                    }
                    if child.parent_error != Some(c.error) {
                        return Err(VirtualGeometryError::DagInvariant(
                            "child parent_error does not match parent error",
                        ));
                    }
                }
            }

            if c.parent_ids.is_empty() {
                if c.parent_error.is_some() {
                    return Err(VirtualGeometryError::DagInvariant(
                        "root cluster must have parent_error == None",
                    ));
                }
                actual_roots.push(c.id);
            } else {
                let pe = c.parent_error.ok_or(VirtualGeometryError::DagInvariant(
                    "non-root cluster missing parent_error",
                ))?;
                if !pe.is_finite() || pe + 1.0e-6 < c.error {
                    return Err(VirtualGeometryError::DagInvariant(
                        "child parent_error must be finite and >= self error",
                    ));
                }
                if !c.parent_bounds.contains_sphere(&c.bounds, 1.0e-3) {
                    return Err(VirtualGeometryError::DagInvariant(
                        "child parent_bounds do not enclose child bounds",
                    ));
                }
                if let Some((prev_err, prev_bounds)) = group_meta.get(&c.group_id) {
                    if *prev_err != c.parent_error {
                        return Err(VirtualGeometryError::DagInvariant(
                            "sibling clusters disagree on parent_error",
                        ));
                    }
                    if (prev_bounds.radius - c.parent_bounds.radius).abs() > 1.0e-4 {
                        return Err(VirtualGeometryError::DagInvariant(
                            "sibling clusters disagree on parent_bounds",
                        ));
                    }
                } else {
                    group_meta.insert(c.group_id, (c.parent_error, c.parent_bounds));
                }
                for &pid in &c.parent_ids {
                    let parent = self.clusters.get(pid as usize).ok_or(
                        VirtualGeometryError::DagInvariant("parent id out of bounds"),
                    )?;
                    if !parent.child_ids.contains(&c.id) {
                        return Err(VirtualGeometryError::DagInvariant(
                            "missing reciprocal child link",
                        ));
                    }
                }
            }
        }

        if max_lod + 1 != self.level_count {
            return Err(VirtualGeometryError::DagInvariant(
                "level_count does not match max cluster lod_level",
            ));
        }
        if actual_leaves != self.leaf_ids {
            return Err(VirtualGeometryError::DagInvariant(
                "leaf_ids do not match actual LOD 0 leaves",
            ));
        }
        if actual_roots != self.root_ids {
            return Err(VirtualGeometryError::DagInvariant(
                "root_ids do not match actual root nodes",
            ));
        }
        Ok(())
    }

    /// Return the total number of triangles across all LOD 0 leaf clusters.
    #[must_use]
    pub fn leaf_triangle_count(&self) -> u64 {
        self.leaf_ids
            .iter()
            .map(|&id| u64::from(self.clusters[id as usize].triangle_count))
            .sum()
    }
}
