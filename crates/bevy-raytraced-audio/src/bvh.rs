//! Dynamic triangle mesh and median-split Bounding Volume Hierarchy (`AcousticBvh`)
//! supporting incremental refit and full rebuild without pre-baked static zones.

use crate::material::MaterialId;
use crate::math::{Aabb, Ray, Vec3, intersect_ray_triangle};
use serde::{Deserialize, Serialize};

/// Maximum triangles stored inside a single BVH leaf node.
const LEAF_CAPACITY: usize = 4;

/// A single triangle with material and dynamic group metadata.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AcousticTriangle {
    /// First vertex in world space.
    pub v0: Vec3,
    /// Second vertex in world space.
    pub v1: Vec3,
    /// Third vertex in world space.
    pub v2: Vec3,
    /// Precomputed unit geometric normal.
    pub normal: Vec3,
    /// Acoustic material assigned to this surface.
    pub material_id: MaterialId,
    /// Logical group ID (e.g., door, wall, prop) for dynamic toggle/translation.
    pub group_id: u32,
    /// Whether rays hit both front and back faces.
    pub double_sided: bool,
    /// Whether this triangle participates in ray intersection queries.
    pub enabled: bool,
}

impl AcousticTriangle {
    /// Creates an enabled double-sided acoustic triangle and computes its normal.
    #[must_use]
    pub fn new(v0: Vec3, v1: Vec3, v2: Vec3, material_id: MaterialId, group_id: u32) -> Self {
        let normal = (v1 - v0).cross(v2 - v0).normalize_or(Vec3::UP);
        Self {
            v0: v0.sanitize(),
            v1: v1.sanitize(),
            v2: v2.sanitize(),
            normal,
            material_id,
            group_id,
            double_sided: true,
            enabled: true,
        }
    }

    /// World-space bounding box of this triangle.
    #[must_use]
    pub fn aabb(&self) -> Aabb {
        Aabb::from_triangle(self.v0, self.v1, self.v2)
    }

    /// Triangle centroid used for median-split partitioning.
    #[must_use]
    pub fn centroid(&self) -> Vec3 {
        (self.v0 + self.v1 + self.v2) * (1.0 / 3.0)
    }

    /// Surface area in square meters.
    #[must_use]
    pub fn area(&self) -> f32 {
        0.5 * (self.v1 - self.v0).cross(self.v2 - self.v0).length()
    }

    /// Translates all three vertices by `delta`.
    pub fn translate(&mut self, delta: Vec3) {
        let d = delta.sanitize();
        self.v0 = (self.v0 + d).sanitize();
        self.v1 = (self.v1 + d).sanitize();
        self.v2 = (self.v2 + d).sanitize();
    }
}

/// Closest or ordered hit returned by [`AcousticBvh`] queries.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BvhHit {
    /// Index into the BVH triangle slice.
    pub tri_index: usize,
    /// Parametric ray distance.
    pub t: f32,
    /// World-space hit position.
    pub point: Vec3,
    /// Unit hit normal oriented to oppose the ray when double-sided.
    pub normal: Vec3,
    /// Material ID of the struck triangle.
    pub material_id: MaterialId,
    /// Logical group ID of the struck triangle.
    pub group_id: u32,
}

/// Editable container of [`AcousticTriangle`] primitives.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AcousticMesh {
    /// Stored triangles.
    pub triangles: Vec<AcousticTriangle>,
}

impl AcousticMesh {
    /// Creates an empty mesh.
    #[must_use]
    pub fn new() -> Self {
        Self {
            triangles: Vec::new(),
        }
    }

    /// Appends a single triangle.
    pub fn push_triangle(&mut self, tri: AcousticTriangle) {
        self.triangles.push(tri);
    }

    /// Appends a quad split into two triangles (`v0, v1, v2` and `v0, v2, v3`).
    pub fn push_quad(
        &mut self,
        v0: Vec3,
        v1: Vec3,
        v2: Vec3,
        v3: Vec3,
        material_id: MaterialId,
        group_id: u32,
    ) {
        self.triangles
            .push(AcousticTriangle::new(v0, v1, v2, material_id, group_id));
        self.triangles
            .push(AcousticTriangle::new(v0, v2, v3, material_id, group_id));
    }

    /// Merges another mesh's triangles into this mesh.
    pub fn append(&mut self, mut other: Self) {
        self.triangles.append(&mut other.triangles);
    }

    /// Enables or disables all triangles belonging to `group_id`.
    pub fn set_group_enabled(&mut self, group_id: u32, enabled: bool) -> usize {
        let mut count = 0;
        for tri in &mut self.triangles {
            if tri.group_id == group_id {
                tri.enabled = enabled;
                count += 1;
            }
        }
        count
    }

    /// Translates all triangles belonging to `group_id`.
    pub fn translate_group(&mut self, group_id: u32, delta: Vec3) -> usize {
        let mut count = 0;
        for tri in &mut self.triangles {
            if tri.group_id == group_id {
                tri.translate(delta);
                count += 1;
            }
        }
        count
    }

    /// Returns total triangle count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.triangles.len()
    }

    /// Returns true if the mesh has no triangles.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }
}

#[derive(Debug, Clone, Copy)]
struct BvhNode {
    bounds: Aabb,
    /// For internal nodes: left child index (right child is stored in `right_or_count`).
    /// For leaf nodes: start index in `tri_indices`.
    left_or_start: usize,
    /// For internal nodes: right child index.
    /// For leaf nodes: number of triangles.
    right_or_count: usize,
    is_leaf: bool,
}

/// Dynamic median-split Bounding Volume Hierarchy for real-time acoustic ray queries.
#[derive(Debug, Clone, Default)]
pub struct AcousticBvh {
    triangles: Vec<AcousticTriangle>,
    tri_indices: Vec<usize>,
    nodes: Vec<BvhNode>,
}

impl AcousticBvh {
    /// Builds a new BVH over `triangles`.
    #[must_use]
    pub fn build(triangles: Vec<AcousticTriangle>) -> Self {
        let mut bvh = Self {
            triangles,
            tri_indices: Vec::new(),
            nodes: Vec::new(),
        };
        bvh.rebuild();
        bvh
    }

    /// Builds a new BVH from an [`AcousticMesh`].
    #[must_use]
    pub fn from_mesh(mesh: AcousticMesh) -> Self {
        Self::build(mesh.triangles)
    }

    /// Rebuilds the entire median-split BVH topology from current triangles.
    pub fn rebuild(&mut self) {
        self.nodes.clear();
        let n = self.triangles.len();
        self.tri_indices = (0..n).collect();
        if n == 0 {
            return;
        }
        self.nodes.reserve(n.saturating_mul(2));
        let _root = self.build_range(0, n);
    }

    fn build_range(&mut self, start: usize, end: usize) -> usize {
        let node_idx = self.nodes.len();
        self.nodes.push(BvhNode {
            bounds: Aabb::empty(),
            left_or_start: start,
            right_or_count: end - start,
            is_leaf: true,
        });

        let mut bounds = Aabb::empty();
        let mut centroid_bounds = Aabb::empty();
        for &tri_idx in &self.tri_indices[start..end] {
            let tri = &self.triangles[tri_idx];
            bounds = bounds.union(tri.aabb());
            centroid_bounds.expand_point(tri.centroid());
        }

        let count = end - start;
        if count <= LEAF_CAPACITY {
            self.nodes[node_idx] = BvhNode {
                bounds,
                left_or_start: start,
                right_or_count: count,
                is_leaf: true,
            };
            return node_idx;
        }

        let axis = centroid_bounds.longest_axis();
        let mid = start + count / 2;
        let triangles = &self.triangles;
        self.tri_indices[start..end].select_nth_unstable_by(mid - start, |&a, &b| {
            let ca = triangles[a].centroid().axis(axis);
            let cb = triangles[b].centroid().axis(axis);
            ca.total_cmp(&cb)
        });

        // Preorder layout guarantees parent index < child indices for bottom-up refit.
        let left = self.build_range(start, mid);
        let right = self.build_range(mid, end);
        self.nodes[node_idx] = BvhNode {
            bounds,
            left_or_start: left,
            right_or_count: right,
            is_leaf: false,
        };
        node_idx
    }

    /// Incrementally refits all node bounding boxes bottom-up without changing topology.
    pub fn refit(&mut self) {
        for idx in (0..self.nodes.len()).rev() {
            let node = self.nodes[idx];
            let bounds = if node.is_leaf {
                let mut acc = Aabb::empty();
                let end = node.left_or_start + node.right_or_count;
                for &tri_idx in &self.tri_indices[node.left_or_start..end] {
                    acc = acc.union(self.triangles[tri_idx].aabb());
                }
                acc
            } else {
                self.nodes[node.left_or_start]
                    .bounds
                    .union(self.nodes[node.right_or_count].bounds)
            };
            self.nodes[idx].bounds = bounds;
        }
    }

    /// Toggles all triangles matching `group_id` immediately (e.g., opening/closing a door).
    pub fn set_group_enabled(&mut self, group_id: u32, enabled: bool) -> usize {
        let mut changed = 0;
        for tri in &mut self.triangles {
            if tri.group_id == group_id {
                tri.enabled = enabled;
                changed += 1;
            }
        }
        changed
    }

    /// Translates all triangles matching `group_id` and performs an incremental BVH refit.
    pub fn translate_group(&mut self, group_id: u32, delta: Vec3) -> usize {
        let mut changed = 0;
        for tri in &mut self.triangles {
            if tri.group_id == group_id {
                tri.translate(delta);
                changed += 1;
            }
        }
        if changed > 0 {
            self.refit();
        }
        changed
    }

    /// Replaces the underlying triangles and rebuilds the hierarchy.
    pub fn replace_triangles(&mut self, triangles: Vec<AcousticTriangle>) {
        self.triangles = triangles;
        self.rebuild();
    }

    /// Returns the root bounding box if non-empty.
    #[must_use]
    pub fn root_bounds(&self) -> Option<Aabb> {
        self.nodes.first().map(|n| n.bounds)
    }

    /// Returns total triangle count.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// Returns total BVH node count.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Returns true if no triangles are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Read-only access to the stored triangles.
    #[must_use]
    pub fn triangles(&self) -> &[AcousticTriangle] {
        &self.triangles
    }

    /// Returns the closest enabled triangle hit within `[t_min, t_max]`.
    #[must_use]
    pub fn closest_hit(&self, ray: Ray, t_min: f32, t_max: f32) -> Option<BvhHit> {
        if self.nodes.is_empty() || !t_max.is_finite() || t_max < t_min {
            return None;
        }
        let mut best_t = t_max;
        let mut best: Option<BvhHit> = None;
        let mut stack = [0usize; 64];
        let mut sp = 1usize;
        stack[0] = 0;

        while sp > 0 {
            sp -= 1;
            let node = self.nodes[stack[sp]];
            if node.bounds.intersect_ray(ray, best_t).is_none() {
                continue;
            }
            if node.is_leaf {
                let end = node.left_or_start + node.right_or_count;
                for &tri_idx in &self.tri_indices[node.left_or_start..end] {
                    let tri = &self.triangles[tri_idx];
                    if !tri.enabled {
                        continue;
                    }
                    if let Some(hit) = intersect_ray_triangle(
                        ray,
                        tri.v0,
                        tri.v1,
                        tri.v2,
                        t_min,
                        best_t,
                        tri.double_sided,
                    ) {
                        best_t = hit.t;
                        best = Some(BvhHit {
                            tri_index: tri_idx,
                            t: hit.t,
                            point: hit.point,
                            normal: hit.normal,
                            material_id: tri.material_id,
                            group_id: tri.group_id,
                        });
                    }
                }
            } else {
                let left_idx = node.left_or_start;
                let right_idx = node.right_or_count;
                let left_t = self.nodes[left_idx].bounds.intersect_ray(ray, best_t);
                let right_t = self.nodes[right_idx].bounds.intersect_ray(ray, best_t);
                match (left_t, right_t) {
                    (Some(lt), Some(rt)) => {
                        if sp + 2 <= stack.len() {
                            if lt <= rt {
                                stack[sp] = right_idx;
                                stack[sp + 1] = left_idx;
                            } else {
                                stack[sp] = left_idx;
                                stack[sp + 1] = right_idx;
                            }
                            sp += 2;
                        }
                    }
                    (Some(_), None) => {
                        if sp < stack.len() {
                            stack[sp] = left_idx;
                            sp += 1;
                        }
                    }
                    (None, Some(_)) => {
                        if sp < stack.len() {
                            stack[sp] = right_idx;
                            sp += 1;
                        }
                    }
                    (None, None) => {}
                }
            }
        }
        best
    }

    /// Returns true if any enabled triangle intersects the ray in `[t_min, t_max]`.
    #[must_use]
    pub fn any_hit(&self, ray: Ray, t_min: f32, t_max: f32) -> bool {
        self.closest_hit(ray, t_min, t_max).is_some()
    }

    /// Collects all enabled triangle intersections along `[t_min, t_max]`, sorted
    /// by ascending `t` and truncated to `max_hits`.
    ///
    /// Uses a fixed 64-entry traversal stack to avoid per-query stack heap allocation.
    #[must_use]
    pub fn all_hits_sorted(
        &self,
        ray: Ray,
        t_min: f32,
        t_max: f32,
        max_hits: usize,
    ) -> Vec<BvhHit> {
        if self.nodes.is_empty()
            || max_hits == 0
            || !ray.origin.is_finite()
            || !ray.dir.is_finite()
            || !t_min.is_finite()
            || !t_max.is_finite()
            || t_max < t_min
        {
            return Vec::new();
        }
        let mut hits: Vec<BvhHit> = Vec::with_capacity(max_hits.min(16));
        let mut t_limit = t_max;
        let mut worst_idx = 0usize;
        let mut stack = [0usize; 64];
        let mut sp = 1usize;
        stack[0] = 0;

        while sp > 0 {
            sp -= 1;
            let node = self.nodes[stack[sp]];
            if node.bounds.intersect_ray(ray, t_limit).is_none() {
                continue;
            }
            if node.is_leaf {
                let end = node.left_or_start + node.right_or_count;
                for &tri_idx in &self.tri_indices[node.left_or_start..end] {
                    let tri = &self.triangles[tri_idx];
                    if !tri.enabled {
                        continue;
                    }
                    if let Some(hit) = intersect_ray_triangle(
                        ray,
                        tri.v0,
                        tri.v1,
                        tri.v2,
                        t_min,
                        t_limit,
                        tri.double_sided,
                    ) {
                        let entry = BvhHit {
                            tri_index: tri_idx,
                            t: hit.t,
                            point: hit.point,
                            normal: hit.normal,
                            material_id: tri.material_id,
                            group_id: tri.group_id,
                        };
                        if hits.len() < max_hits {
                            hits.push(entry);
                            if hits.len() == max_hits {
                                worst_idx = 0;
                                t_limit = hits[0].t;
                                for (i, h) in hits.iter().enumerate().skip(1) {
                                    if h.t > t_limit {
                                        t_limit = h.t;
                                        worst_idx = i;
                                    }
                                }
                            }
                        } else if entry.t < t_limit {
                            hits[worst_idx] = entry;
                            worst_idx = 0;
                            t_limit = hits[0].t;
                            for (i, h) in hits.iter().enumerate().skip(1) {
                                if h.t > t_limit {
                                    t_limit = h.t;
                                    worst_idx = i;
                                }
                            }
                        }
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.left_or_start;
                stack[sp + 1] = node.right_or_count;
                sp += 2;
            }
        }
        hits.sort_by(|a, b| a.t.total_cmp(&b.t));
        hits
    }
}
