//! Pure-Rust BVH ray query accelerator and energy-conserving hosiery ray bounce.

use ef_cloth_hair_sim::{
    HosieryOpticalParams, evaluate_fishnet_coverage, evaluate_hosiery_transmittance,
};
use serde::{Deserialize, Serialize};

use crate::PathTraceError;

const BVH_LEAF_MAX_TRIANGLES: usize = 4;
const RAY_EPSILON: f32 = 1.0e-6;
const HOSIERY_FILTER_WIDTH_MM: f32 = 0.15;

/// 3D single-precision vector.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    /// X component.
    pub x: f32,
    /// Y component.
    pub y: f32,
    /// Z component.
    pub z: f32,
}

impl Vec3 {
    /// Zero vector.
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);

    /// Construct a vector from components.
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    /// Converts to a `glam::Vec3`.
    pub const fn to_glam(self) -> glam::Vec3 {
        glam::Vec3::new(self.x, self.y, self.z)
    }

    /// Converts from a `glam::Vec3`.
    pub const fn from_glam(v: glam::Vec3) -> Self {
        Self::new(v.x, v.y, v.z)
    }

    /// Component-wise addition.
    pub fn add_vec(self, other: Self) -> Self {
        Self::from_glam(self.to_glam() + other.to_glam())
    }

    /// Component-wise subtraction.
    pub fn sub_vec(self, other: Self) -> Self {
        Self::from_glam(self.to_glam() - other.to_glam())
    }

    /// Scalar multiplication.
    pub fn scale(self, s: f32) -> Self {
        Self::from_glam(self.to_glam() * s)
    }

    /// Dot product.
    pub fn dot(self, other: Self) -> f32 {
        self.to_glam().dot(other.to_glam())
    }

    /// Cross product.
    pub fn cross(self, other: Self) -> Self {
        Self::from_glam(self.to_glam().cross(other.to_glam()))
    }

    /// Squared Euclidean length.
    pub fn length_sq(self) -> f32 {
        self.to_glam().length_squared()
    }

    /// Euclidean length.
    pub fn length(self) -> f32 {
        self.to_glam().length()
    }

    /// Normalized unit vector, or [`Vec3::ZERO`] if degenerate.
    pub fn normalize(self) -> Self {
        let g = self.to_glam();
        let len = g.length();
        if len.is_finite() && len > RAY_EPSILON {
            Self::from_glam(g * (1.0 / len))
        } else {
            Self::ZERO
        }
    }

    /// Component-wise minimum.
    pub fn min(self, other: Self) -> Self {
        Self::from_glam(self.to_glam().min(other.to_glam()))
    }

    /// Component-wise maximum.
    pub fn max(self, other: Self) -> Self {
        Self::from_glam(self.to_glam().max(other.to_glam()))
    }

    /// Indexed component accessor (`0` = x, `1` = y, `2` = z).
    pub const fn component(self, axis: usize) -> f32 {
        match axis {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    /// Return `true` when all components are finite.
    pub fn is_finite(self) -> bool {
        self.to_glam().is_finite()
    }
}

impl std::ops::Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        self.add_vec(rhs)
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        self.sub_vec(rhs)
    }
}

/// Parametric ray segment `[t_min, t_max]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ray {
    /// Ray origin in world space.
    pub origin: Vec3,
    /// Ray direction in world space (need not be unit-length for intersection math).
    pub dir: Vec3,
    /// Minimum valid hit distance.
    pub t_min: f32,
    /// Maximum valid hit distance.
    pub t_max: f32,
}

impl Ray {
    /// Construct a new ray segment.
    pub const fn new(origin: Vec3, dir: Vec3, t_min: f32, t_max: f32) -> Self {
        Self {
            origin,
            dir,
            t_min,
            t_max,
        }
    }

    /// Evaluate the point `origin + dir * t`.
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.dir.scale(t)
    }

    fn is_valid(&self) -> bool {
        self.origin.is_finite()
            && self.dir.is_finite()
            && self.dir.length_sq() > RAY_EPSILON * RAY_EPSILON
            && self.t_min.is_finite()
            && self.t_max.is_finite()
            && self.t_max >= self.t_min
    }
}

/// Axis-aligned bounding box used inside the BVH hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    /// Minimum corner coordinates.
    pub min: Vec3,
    /// Maximum corner coordinates.
    pub max: Vec3,
}

impl Aabb {
    /// Empty inverted box suitable for iterative expansion.
    pub const EMPTY: Self = Self {
        min: Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY),
        max: Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY),
    };

    /// Construct a box enclosing a single point.
    pub const fn from_point(p: Vec3) -> Self {
        Self { min: p, max: p }
    }

    /// Expand this box to enclose `p`.
    pub fn expand_point(&mut self, p: Vec3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }

    /// Expand this box to enclose `other`.
    pub fn expand_aabb(&mut self, other: Self) {
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }

    /// Geometric center of the bounding box.
    pub fn center(&self) -> Vec3 {
        (self.min + self.max).scale(0.5)
    }

    /// Extent vector `max - min`.
    pub fn extent(&self) -> Vec3 {
        self.max - self.min
    }

    /// Slab intersection test returning whether `ray` hits within `[ray.t_min, max_t]`.
    pub fn intersect(&self, ray: &Ray, max_t: f32) -> bool {
        if !self.min.is_finite()
            || !self.max.is_finite()
            || self.min.x > self.max.x
            || self.min.y > self.max.y
            || self.min.z > self.max.z
            || !ray.is_valid()
            || !max_t.is_finite()
            || max_t < ray.t_min
        {
            return false;
        }
        let mut t_enter = ray.t_min;
        let mut t_exit = max_t;

        for axis in 0..3 {
            let origin = ray.origin.component(axis);
            let dir = ray.dir.component(axis);
            let min_b = self.min.component(axis);
            let max_b = self.max.component(axis);

            if dir.abs() < RAY_EPSILON {
                if origin < min_b || origin > max_b {
                    return false;
                }
                continue;
            }

            let inv_d = 1.0 / dir;
            let mut t0 = (min_b - origin) * inv_d;
            let mut t1 = (max_b - origin) * inv_d;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            t_enter = t_enter.max(t0);
            t_exit = t_exit.min(t1);
            if t_exit < t_enter {
                return false;
            }
        }
        true
    }
}

/// Indexed world-space triangle primitive.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Triangle {
    /// First vertex.
    pub v0: Vec3,
    /// Second vertex.
    pub v1: Vec3,
    /// Third vertex.
    pub v2: Vec3,
    /// Opaque material identifier associated with this primitive.
    pub material_id: u32,
}

impl Triangle {
    /// Construct a triangle with a material identifier.
    pub const fn new(v0: Vec3, v1: Vec3, v2: Vec3, material_id: u32) -> Self {
        Self {
            v0,
            v1,
            v2,
            material_id,
        }
    }

    /// Tight axis-aligned bounding box around the three vertices.
    pub fn bounds(&self) -> Aabb {
        let mut aabb = Aabb::from_point(self.v0);
        aabb.expand_point(self.v1);
        aabb.expand_point(self.v2);
        aabb
    }

    /// Triangle vertex centroid.
    pub fn centroid(&self) -> Vec3 {
        (self.v0 + self.v1 + self.v2).scale(1.0 / 3.0)
    }

    /// Unit geometric face normal.
    pub fn normal(&self) -> Vec3 {
        (self.v1 - self.v0).cross(self.v2 - self.v0).normalize()
    }

    /// Moller-Trumbore ray-triangle intersection returning `(t, u, v)`.
    pub fn intersect(&self, ray: &Ray, max_t: f32) -> Option<(f32, f32, f32)> {
        if !ray.is_valid()
            || !max_t.is_finite()
            || !self.v0.is_finite()
            || !self.v1.is_finite()
            || !self.v2.is_finite()
        {
            return None;
        }
        let edge1 = self.v1 - self.v0;
        let edge2 = self.v2 - self.v0;
        let pvec = ray.dir.cross(edge2);
        let det = edge1.dot(pvec);
        if !det.is_finite() || det.abs() < RAY_EPSILON {
            return None;
        }

        let inv_det = 1.0 / det;
        let tvec = ray.origin - self.v0;
        let u = tvec.dot(pvec) * inv_det;
        if !u.is_finite() || !(0.0..=1.0).contains(&u) {
            return None;
        }

        let qvec = tvec.cross(edge1);
        let v = ray.dir.dot(qvec) * inv_det;
        if !v.is_finite() || v < 0.0 || u + v > 1.0 {
            return None;
        }

        let t = edge2.dot(qvec) * inv_det;
        if t.is_finite() && t >= ray.t_min && t <= max_t {
            Some((t, u, v))
        } else {
            None
        }
    }
}

/// Discriminant differentiating internal BVH split nodes from triangle leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BvhNodeKind {
    /// Internal node referencing two child indices inside `BvhTree::nodes`.
    Internal {
        /// Left child index.
        left: usize,
        /// Right child index.
        right: usize,
    },
    /// Leaf node referencing a contiguous slice inside `BvhTree::triangles`.
    Leaf {
        /// Starting index into the reordered triangle array.
        start: usize,
        /// Number of triangles in the leaf.
        count: usize,
    },
}

/// Node stored in a contiguous [`BvhTree`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BvhNode {
    /// World-space bounding box enclosing all primitives in this subtree.
    pub bounds: Aabb,
    /// Internal branch or leaf range.
    pub kind: BvhNodeKind,
}

/// Closest ray intersection record emitted by [`BvhTree::intersect_ray`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RayHit {
    /// Hit distance along the ray.
    pub t: f32,
    /// World-space intersection point.
    pub point: Vec3,
    /// Unit geometric face normal at the hit triangle.
    pub normal: Vec3,
    /// First barycentric coordinate.
    pub u: f32,
    /// Second barycentric coordinate.
    pub v: f32,
    /// Index of the hit triangle inside `BvhTree::triangles`.
    pub triangle_index: usize,
    /// Material identifier of the hit triangle.
    pub material_id: u32,
}

/// Headless binary bounding volume hierarchy over triangle primitives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BvhTree {
    nodes: Vec<BvhNode>,
    triangles: Vec<Triangle>,
}

impl BvhTree {
    /// Build a balanced median-split BVH from `triangles`.
    pub fn build(mut triangles: Vec<Triangle>) -> Self {
        if triangles.is_empty() {
            return Self {
                nodes: Vec::new(),
                triangles,
            };
        }

        let mut nodes = Vec::with_capacity(triangles.len().saturating_mul(2));
        let len = triangles.len();
        let _ = build_node(&mut nodes, &mut triangles, 0, len);
        Self { nodes, triangles }
    }

    /// Return `true` when the hierarchy contains no triangles.
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Number of nodes in the acceleration structure.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Number of triangles stored in the acceleration structure.
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// Root bounding box, if non-empty.
    pub fn root_bounds(&self) -> Option<Aabb> {
        self.nodes.first().map(|node| node.bounds)
    }

    /// Trace `ray` through the BVH and return the closest hit within `[t_min, t_max]`.
    pub fn intersect_ray(&self, ray: &Ray) -> Option<RayHit> {
        if self.nodes.is_empty() || !ray.is_valid() {
            return None;
        }

        let mut closest_t = ray.t_max;
        let mut best_hit: Option<RayHit> = None;
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        let max_visits = self.nodes.len().saturating_mul(2).max(1);
        let mut visits = 0usize;

        while let Some(node_idx) = stack.pop() {
            visits = visits.saturating_add(1);
            if visits > max_visits {
                break;
            }
            let Some(&node) = self.nodes.get(node_idx) else {
                continue;
            };
            if !node.bounds.intersect(ray, closest_t) {
                continue;
            }

            match node.kind {
                BvhNodeKind::Internal { left, right } => {
                    if stack.len() < max_visits {
                        stack.push(right);
                        stack.push(left);
                    }
                }
                BvhNodeKind::Leaf { start, count } => {
                    let Some(end) = start.checked_add(count) else {
                        continue;
                    };
                    let Some(leaf_tris) = self.triangles.get(start..end) else {
                        continue;
                    };
                    for (offset, &tri) in leaf_tris.iter().enumerate() {
                        if let Some((t, u, v)) = tri.intersect(ray, closest_t) {
                            closest_t = t;
                            best_hit = Some(RayHit {
                                t,
                                point: ray.at(t),
                                normal: tri.normal(),
                                u,
                                v,
                                triangle_index: start + offset,
                                material_id: tri.material_id,
                            });
                        }
                    }
                }
            }
        }

        best_hit
    }
}

fn build_node(
    nodes: &mut Vec<BvhNode>,
    triangles: &mut [Triangle],
    start: usize,
    end: usize,
) -> usize {
    let mut bounds = Aabb::EMPTY;
    let mut centroid_bounds = Aabb::EMPTY;
    for tri in &triangles[start..end] {
        bounds.expand_aabb(tri.bounds());
        centroid_bounds.expand_point(tri.centroid());
    }

    let count = end - start;
    let node_index = nodes.len();
    nodes.push(BvhNode {
        bounds,
        kind: BvhNodeKind::Leaf { start, count },
    });

    if count <= BVH_LEAF_MAX_TRIANGLES {
        return node_index;
    }

    let extent = centroid_bounds.extent();
    let axis = if extent.y > extent.x && extent.y >= extent.z {
        1
    } else if extent.z > extent.x {
        2
    } else {
        0
    };

    let slice = &mut triangles[start..end];
    slice.sort_by(|a, b| {
        a.centroid()
            .component(axis)
            .total_cmp(&b.centroid().component(axis))
    });

    let mid = start + count / 2;
    let left = build_node(nodes, triangles, start, mid);
    let right = build_node(nodes, triangles, mid, end);
    nodes[node_index].kind = BvhNodeKind::Internal { left, right };
    node_index
}

/// Energy-conserving optical interaction summary for a ray striking hosiery/fishnet geometry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HosieryBounceResult {
    /// Effective fraction of background radiance transmitted through pores and sheer weave.
    pub transmittance: f32,
    /// Effective fraction reflected by anisotropic microcylinder sheen.
    pub reflectance: f32,
    /// Effective fraction absorbed by dye/fiber cross-section.
    pub absorbed: f32,
    /// Analytical band-limited cord coverage (`0.0..=1.0`).
    pub fishnet_coverage: f32,
    /// Sum `transmittance + reflectance + absorbed`, conserved near `1.0`.
    pub energy_sum: f32,
}

/// Evaluate a physically energy-conserving ray bounce through stretched stockings,
/// tights, fishnets, or lace using `ef-cloth-hair-sim` analytical optics.
pub fn evaluate_hosiery_ray_bounce(
    params: &HosieryOpticalParams,
    stretch_u: f32,
    stretch_v: f32,
    cos_theta: f32,
    uv: [f32; 2],
) -> Result<HosieryBounceResult, PathTraceError> {
    if !stretch_u.is_finite() || !stretch_v.is_finite() || stretch_u <= 0.0 || stretch_v <= 0.0 {
        return Err(PathTraceError::InvalidInput(
            "hosiery stretch factors must be finite and strictly positive",
        ));
    }
    if !cos_theta.is_finite() || !(0.0..=1.0).contains(&cos_theta) {
        return Err(PathTraceError::InvalidInput(
            "cos_theta must be finite and within 0.0..=1.0",
        ));
    }
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return Err(PathTraceError::InvalidInput(
            "hosiery uv coordinates must be finite",
        ));
    }
    validate_optical_params(params)?;

    let area_stretch_raw = stretch_u * stretch_v;
    if !area_stretch_raw.is_finite() {
        return Err(PathTraceError::InvalidInput(
            "hosiery stretch product must be finite",
        ));
    }
    let area_stretch = area_stretch_raw.max(1.0e-4);
    let fiber = evaluate_hosiery_transmittance(cos_theta, area_stretch, params);
    let fishnet =
        evaluate_fishnet_coverage(uv, [stretch_u, stretch_v], HOSIERY_FILTER_WIDTH_MM, params);

    let coverage = fishnet.coverage.clamp(0.0, 1.0);
    let open_aperture = 1.0 - coverage;
    let transmittance = (open_aperture + coverage * fiber.transmittance).clamp(0.0, 1.0);
    let remaining = (1.0 - transmittance).clamp(0.0, 1.0);
    let reflectance = (fiber.anisotropic_sheen * coverage)
        .clamp(0.0, 1.0)
        .min(remaining);
    let absorbed = (remaining - reflectance).clamp(0.0, 1.0);
    let energy_sum = transmittance + reflectance + absorbed;

    Ok(HosieryBounceResult {
        transmittance,
        reflectance,
        absorbed,
        fishnet_coverage: coverage,
        energy_sum,
    })
}

fn validate_optical_params(params: &HosieryOpticalParams) -> Result<(), PathTraceError> {
    let all_finite = params.denier.is_finite()
        && params.extinction_sigma.is_finite()
        && params.rest_thickness.is_finite()
        && params.sheen_strength.is_finite()
        && params.anisotropy.is_finite()
        && params.lattice_pitch_mm.is_finite()
        && params.cord_radius_mm.is_finite()
        && params.knot_bulge_strength.is_finite();
    if !all_finite {
        return Err(PathTraceError::InvalidInput(
            "hosiery optical parameters must be finite",
        ));
    }
    Ok(())
}
