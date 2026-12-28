//! Explicit scalp proxy ellipsoid/mesh binding, BVH-accelerated signed
//! head-clearance query, pre-clearance projection, and hairline root sampling.

use std::f32::consts::{PI, TAU};
use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::math::{Aabb3, Rng64, Vec3, Vec3Ext};

/// Errors produced when building or querying a scalp proxy.
#[derive(Debug, Error, PartialEq)]
pub enum ScalpError {
    #[error("ellipsoid radii must be strictly positive and finite, got {0:?}")]
    InvalidRadii([f32; 3]),
    #[error("minimum clearance must be non-negative and finite, got {0}")]
    InvalidClearance(f32),
    #[error("triangle index {index} references missing vertex (vertex count {vertex_count})")]
    IndexOutOfBounds { index: u32, vertex_count: usize },
    #[error("scalp proxy mesh must contain at least one triangle")]
    EmptyMesh,
}

/// Analytic head-shell ellipsoid centered in character head-local space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScalpEllipsoid {
    pub center: Vec3,
    pub radii: Vec3,
    pub min_clearance: f32,
}

impl Default for ScalpEllipsoid {
    fn default() -> Self {
        Self {
            center: Vec3::new(0.0, 0.0, 0.0),
            radii: Vec3::new(0.088, 0.105, 0.098),
            min_clearance: 0.0025,
        }
    }
}

impl ScalpEllipsoid {
    /// Validates and constructs an ellipsoid proxy.
    pub fn new(center: Vec3, radii: Vec3, min_clearance: f32) -> Result<Self, ScalpError> {
        if !radii.is_finite() || radii.x <= 0.0 || radii.y <= 0.0 || radii.z <= 0.0 {
            return Err(ScalpError::InvalidRadii(radii.to_array()));
        }
        if !min_clearance.is_finite() || min_clearance < 0.0 {
            return Err(ScalpError::InvalidClearance(min_clearance));
        }
        Ok(Self {
            center,
            radii,
            min_clearance,
        })
    }

    /// Evaluates first-order signed distance from `point` to the ellipsoid
    /// surface (positive outside, negative inside, zero on shell).
    #[must_use]
    pub fn signed_distance(&self, point: Vec3) -> f32 {
        if !point.is_finite() || !self.center.is_finite() || !self.radii.is_finite() {
            return 0.0;
        }
        let q = point.sub(self.center);
        let nx = q.x / self.radii.x;
        let ny = q.y / self.radii.y;
        let nz = q.z / self.radii.z;
        let k0 = (nx * nx + ny * ny + nz * nz).sqrt();
        if k0 <= 1.0e-7 || !k0.is_finite() {
            return -self.radii.x.min(self.radii.y).min(self.radii.z);
        }
        let gx = q.x / (self.radii.x * self.radii.x);
        let gy = q.y / (self.radii.y * self.radii.y);
        let gz = q.z / (self.radii.z * self.radii.z);
        let k1 = (gx * gx + gy * gy + gz * gz).sqrt();
        if k1 <= 1.0e-7 || !k1.is_finite() {
            return -self.radii.x.min(self.radii.y).min(self.radii.z);
        }
        k0 * (k0 - 1.0) / k1
    }

    /// Outward surface normal estimated at `point` using the ellipsoid gradient.
    #[must_use]
    pub fn outward_normal(&self, point: Vec3) -> Vec3 {
        let q = point.sub(self.center);
        let grad = Vec3::new(
            q.x / (self.radii.x * self.radii.x),
            q.y / (self.radii.y * self.radii.y),
            q.z / (self.radii.z * self.radii.z),
        );
        grad.normalized_or(Vec3::Y)
    }

    /// Projects `point` strictly outside `self.min_clearance` (or custom
    /// `clearance_override` when greater) relative to the ellipsoid shell.
    #[must_use]
    pub fn project_outside(&self, point: Vec3, clearance: f32) -> Vec3 {
        let req = if clearance.is_finite() {
            clearance.max(0.0)
        } else {
            0.0
        };
        let sd = self.signed_distance(point);
        if sd >= req {
            return point;
        }
        let mut p = point;
        let mut normal = self.outward_normal(p);
        if p.dist_sq(self.center) <= 1.0e-10 {
            p = self.center.add(Vec3::Y.scale(self.radii.y + req));
            return p;
        }
        for _ in 0..4 {
            let cur_sd = self.signed_distance(p);
            if cur_sd >= req {
                break;
            }
            normal = self.outward_normal(p);
            let push = (req - cur_sd) + 1.0e-4;
            p = p.add(normal.scale(push));
        }
        // Guarantee non-penetration even for strongly eccentric shapes.
        let final_sd = self.signed_distance(p);
        if final_sd < req {
            let dir = p.sub(self.center).normalized_or(normal);
            let radial_scale = ((dir.x / self.radii.x).powi(2)
                + (dir.y / self.radii.y).powi(2)
                + (dir.z / self.radii.z).powi(2))
            .sqrt()
            .max(1.0e-6);
            let surface_r = 1.0 / radial_scale;
            p = self.center.add(dir.scale(surface_r + req + 5.0e-4));
        }
        p
    }
}

/// Flattened AABB BVH node for fast triangle-mesh clearance queries.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScalpBvhNode {
    pub bounds: Aabb3,
    pub first_or_left: usize,
    pub count_or_right: usize,
    pub is_leaf: bool,
}

/// Closest-point query result against a scalp proxy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClearanceQuery {
    pub signed_distance: f32,
    pub closest_point: Vec3,
    pub normal: Vec3,
}

/// Explicit scalp proxy binding an analytic ellipsoid safety hull together
/// with an optional triangulated scalp mesh indexed by an AABB BVH.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScalpProxy {
    pub ellipsoid: ScalpEllipsoid,
    pub vertices: Vec<Vec3>,
    pub indices: Vec<[u32; 3]>,
    tri_order: Vec<usize>,
    nodes: Vec<ScalpBvhNode>,
}

impl ScalpProxy {
    /// Creates an ellipsoid-only scalp proxy.
    #[must_use]
    pub fn from_ellipsoid(ellipsoid: ScalpEllipsoid) -> Self {
        Self {
            ellipsoid,
            vertices: Vec::new(),
            indices: Vec::new(),
            tri_order: Vec::new(),
            nodes: Vec::new(),
        }
    }

    /// Creates a triangulated UV-sphere scalp mesh matching `ellipsoid`.
    #[must_use]
    pub fn uv_sphere(ellipsoid: ScalpEllipsoid, rings: usize, segments: usize) -> Self {
        let r_count = rings.max(4);
        let s_count = segments.max(6);
        let mut vertices = Vec::with_capacity((r_count + 1) * (s_count + 1));
        for r in 0..=r_count {
            let v = r as f32 / r_count as f32;
            let phi = v * PI;
            let sin_p = phi.sin();
            let cos_p = phi.cos();
            for s in 0..=s_count {
                let u = s as f32 / s_count as f32;
                let theta = u * TAU;
                let p = Vec3::new(
                    ellipsoid.center.x + ellipsoid.radii.x * sin_p * theta.cos(),
                    ellipsoid.center.y + ellipsoid.radii.y * cos_p,
                    ellipsoid.center.z + ellipsoid.radii.z * sin_p * theta.sin(),
                );
                vertices.push(p);
            }
        }
        let stride = s_count + 1;
        let mut indices = Vec::with_capacity(r_count * s_count * 2);
        for r in 0..r_count {
            for s in 0..s_count {
                let a = (r * stride + s) as u32;
                let b = ((r + 1) * stride + s) as u32;
                let c = ((r + 1) * stride + s + 1) as u32;
                let d = (r * stride + s + 1) as u32;
                if r != 0 {
                    indices.push([a, d, b]);
                }
                if r + 1 != r_count {
                    indices.push([d, c, b]);
                }
            }
        }
        Self::from_mesh(ellipsoid, vertices, indices)
            .unwrap_or_else(|_| Self::from_ellipsoid(ellipsoid))
    }

    /// Creates a BVH-accelerated scalp proxy from an explicit triangle mesh and
    /// analytic safety ellipsoid.
    pub fn from_mesh(
        ellipsoid: ScalpEllipsoid,
        vertices: Vec<Vec3>,
        indices: Vec<[u32; 3]>,
    ) -> Result<Self, ScalpError> {
        if indices.is_empty() {
            return Err(ScalpError::EmptyMesh);
        }
        let v_count = vertices.len();
        for tri in &indices {
            for &idx in tri {
                if idx as usize >= v_count {
                    return Err(ScalpError::IndexOutOfBounds {
                        index: idx,
                        vertex_count: v_count,
                    });
                }
            }
        }
        let mut tri_order: Vec<usize> = (0..indices.len()).collect();
        let mut nodes = Vec::with_capacity(indices.len() * 2);
        build_bvh_recursive(
            &vertices,
            &indices,
            &mut tri_order,
            0,
            indices.len(),
            &mut nodes,
        );
        Ok(Self {
            ellipsoid,
            vertices,
            indices,
            tri_order,
            nodes,
        })
    }

    /// Returns the number of BVH nodes built for the proxy mesh.
    #[must_use]
    pub fn bvh_node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Returns the root AABB covering the scalp proxy mesh or ellipsoid.
    #[must_use]
    pub fn bounds(&self) -> Aabb3 {
        if let Some(root) = self.nodes.first() {
            return root.bounds;
        }
        Aabb3 {
            min: self.ellipsoid.center.sub(self.ellipsoid.radii),
            max: self.ellipsoid.center.add(self.ellipsoid.radii),
        }
    }

    /// Queries signed head clearance at `point` using both the BVH mesh (when
    /// present) and the ellipsoid safety shell, returning the stricter
    /// (smaller) clearance so neither surface is penetrated.
    #[must_use]
    pub fn query_clearance(&self, point: Vec3) -> ClearanceQuery {
        if !point.is_finite() {
            return ClearanceQuery {
                signed_distance: 0.0,
                closest_point: self.ellipsoid.center,
                normal: Vec3::Y,
            };
        }
        let ellip_sd = self.ellipsoid.signed_distance(point);
        let ellip_n = self.ellipsoid.outward_normal(point);
        let ellip_closest = point.sub(ellip_n.scale(ellip_sd));

        if self.nodes.is_empty() {
            return ClearanceQuery {
                signed_distance: ellip_sd,
                closest_point: ellip_closest,
                normal: ellip_n,
            };
        }

        let mut best_dist_sq = f32::INFINITY;
        let mut best_closest = ellip_closest;
        let mut best_normal = ellip_n;
        let mut stack = Vec::with_capacity(32);
        stack.push(0usize);

        while let Some(node_idx) = stack.pop() {
            let node = self.nodes[node_idx];
            if node.bounds.distance_sq_to_point(point) >= best_dist_sq {
                continue;
            }
            if node.is_leaf {
                let end = node.first_or_left + node.count_or_right;
                for &tri_idx in &self.tri_order[node.first_or_left..end] {
                    let tri = self.indices[tri_idx];
                    let a = self.vertices[tri[0] as usize];
                    let b = self.vertices[tri[1] as usize];
                    let c = self.vertices[tri[2] as usize];
                    let cp = closest_point_on_triangle(point, a, b, c);
                    let d_sq = point.dist_sq(cp);
                    if d_sq < best_dist_sq {
                        best_dist_sq = d_sq;
                        best_closest = cp;
                        let face_n = b.sub(a).cross(c.sub(a)).normalized_or(ellip_n);
                        // Orient normal outward away from head center.
                        let outward_ref = cp.sub(self.ellipsoid.center);
                        best_normal = if face_n.dot(outward_ref) >= 0.0 {
                            face_n
                        } else {
                            face_n.scale(-1.0)
                        };
                    }
                }
            } else {
                let left = node.first_or_left;
                let right = node.count_or_right;
                let dl = self.nodes[left].bounds.distance_sq_to_point(point);
                let dr = self.nodes[right].bounds.distance_sq_to_point(point);
                if dl <= dr {
                    stack.push(right);
                    stack.push(left);
                } else {
                    stack.push(left);
                    stack.push(right);
                }
            }
        }

        if !best_dist_sq.is_finite() {
            return ClearanceQuery {
                signed_distance: ellip_sd,
                closest_point: ellip_closest,
                normal: ellip_n,
            };
        }
        let mesh_dist = best_dist_sq.sqrt();
        let sign = if point.sub(best_closest).dot(best_normal) >= 0.0 && ellip_sd >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let mesh_sd = sign * mesh_dist;
        if ellip_sd <= mesh_sd {
            ClearanceQuery {
                signed_distance: ellip_sd,
                closest_point: ellip_closest,
                normal: ellip_n,
            }
        } else {
            ClearanceQuery {
                signed_distance: mesh_sd,
                closest_point: best_closest,
                normal: best_normal,
            }
        }
    }

    /// Projects `point` outward so `query_clearance(out).signed_distance >= min_clearance`.
    #[must_use]
    pub fn enforce_point_clearance(&self, point: Vec3, min_clearance: f32) -> Vec3 {
        let finite_req = if min_clearance.is_finite() {
            min_clearance
        } else {
            0.0
        };
        let req = finite_req.max(self.ellipsoid.min_clearance).max(0.0);
        let mut p = self.ellipsoid.project_outside(point, req);
        for _ in 0..5 {
            let q = self.query_clearance(p);
            if q.signed_distance >= req {
                break;
            }
            let push = (req - q.signed_distance) + 2.0e-4;
            p = p.add(q.normal.scale(push));
            p = self.ellipsoid.project_outside(p, req);
        }
        p
    }

    /// Enforces minimum head clearance across every vertex of a strand polyline
    /// and checks segment midpoints so chords cannot slice through the scalp.
    pub fn enforce_strand_clearance(&self, points: &mut [Vec3], min_clearance: f32) {
        let finite_req = if min_clearance.is_finite() {
            min_clearance
        } else {
            0.0
        };
        let req = finite_req.max(self.ellipsoid.min_clearance).max(0.0);
        for p in points.iter_mut() {
            *p = self.enforce_point_clearance(*p, req);
        }
        for i in 0..points.len().saturating_sub(1) {
            let mid = points[i].lerp(points[i + 1], 0.5);
            let q = self.query_clearance(mid);
            if q.signed_distance < req {
                let push = (req - q.signed_distance) + 2.0e-4;
                points[i] = self.enforce_point_clearance(points[i].add(q.normal.scale(push)), req);
                points[i + 1] =
                    self.enforce_point_clearance(points[i + 1].add(q.normal.scale(push)), req);
            }
        }
    }
}

/// Hairline mask defining which region of the scalp ellipsoid emits roots.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HairlineMask {
    /// Minimum normalized `y` at the front (`+Z`) forehead brow line.
    pub forehead_min_y: f32,
    /// Minimum normalized `y` at the back (`-Z`) nape.
    pub nape_min_y: f32,
    /// Minimum `z` value for side ear/temple clearance (excludes face oval).
    pub face_cut_z: f32,
}

impl Default for HairlineMask {
    fn default() -> Self {
        Self {
            forehead_min_y: 0.30,
            nape_min_y: -0.45,
            face_cut_z: 0.34,
        }
    }
}

impl HairlineMask {
    /// Returns `true` if a unit direction on the head shell lies inside the
    /// rooted scalp zone (`+Y` crown, `+Z` face, `-Z` nape).
    #[must_use]
    pub fn contains_dir(&self, dir: Vec3) -> bool {
        let d = dir.normalized_or(Vec3::Y);
        if d.z > self.face_cut_z && d.y < self.forehead_min_y {
            return false;
        }
        if d.y < self.nape_min_y {
            return false;
        }
        // Soft curve rising toward temples and dipping cleanly at the nape.
        let front_factor = ((d.z + 1.0) * 0.5).clamp(0.0, 1.0);
        let threshold =
            self.nape_min_y + (self.forehead_min_y - self.nape_min_y) * front_factor.powf(2.2);
        d.y >= threshold
    }
}

/// Sampled scalp root anchor point ready for guide generation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScalpRootSample {
    pub position: Vec3,
    pub normal: Vec3,
    pub tangent: Vec3,
    pub uv: [f32; 2],
    pub unit_dir: Vec3,
}

/// Generates `target_count` deterministic, well-spaced root samples across the
/// rooted scalp area using a jittered golden-angle spiral projected outside
/// `min_clearance`.
#[must_use]
pub fn sample_scalp_roots(
    scalp: &ScalpProxy,
    mask: HairlineMask,
    target_count: usize,
    seed: u64,
) -> Vec<ScalpRootSample> {
    let mut rng = Rng64::new(seed);
    let mut out = Vec::with_capacity(target_count);
    let golden_angle = PI * (3.0 - 5.0_f32.sqrt());
    let total_candidates = target_count.saturating_mul(6).max(64);
    let req = scalp.ellipsoid.min_clearance;

    for i in 0..total_candidates {
        if out.len() >= target_count {
            break;
        }
        let t = (i as f32 + 0.5) / total_candidates as f32;
        let y = 1.0 - 2.0 * t;
        let r = (1.0 - y * y).max(0.0).sqrt();
        let theta = i as f32 * golden_angle + rng.next_signed() * 0.08;
        let dir = Vec3::new(theta.cos() * r, y, theta.sin() * r).normalized_or(Vec3::Y);
        if !mask.contains_dir(dir) {
            continue;
        }
        let surf = Vec3::new(
            scalp.ellipsoid.center.x + dir.x * scalp.ellipsoid.radii.x,
            scalp.ellipsoid.center.y + dir.y * scalp.ellipsoid.radii.y,
            scalp.ellipsoid.center.z + dir.z * scalp.ellipsoid.radii.z,
        );
        let pos = scalp.enforce_point_clearance(surf, req);
        let normal = scalp.query_clearance(pos).normal;
        let (tangent, _) = normal.orthonormal_basis();
        let u = (dir.z.atan2(dir.x) / TAU + 0.5).clamp(0.0, 1.0);
        let v = (1.0 - dir.y.clamp(-1.0, 1.0).acos() / PI).clamp(0.0, 1.0);
        out.push(ScalpRootSample {
            position: pos,
            normal,
            tangent,
            uv: [u, v],
            unit_dir: dir,
        });
    }

    // Fallback ring near the crown if an aggressive mask rejected too many samples.
    let mut extra = 0usize;
    while out.len() < target_count {
        let theta = extra as f32 * golden_angle;
        let dir = Vec3::new(theta.cos() * 0.35, 0.93, theta.sin() * 0.35).normalized_or(Vec3::Y);
        let surf = Vec3::new(
            scalp.ellipsoid.center.x + dir.x * scalp.ellipsoid.radii.x,
            scalp.ellipsoid.center.y + dir.y * scalp.ellipsoid.radii.y,
            scalp.ellipsoid.center.z + dir.z * scalp.ellipsoid.radii.z,
        );
        let pos = scalp.enforce_point_clearance(surf, req);
        let normal = scalp.query_clearance(pos).normal;
        let (tangent, _) = normal.orthonormal_basis();
        let u = (dir.z.atan2(dir.x) / TAU + 0.5).clamp(0.0, 1.0);
        let v = (1.0 - dir.y.clamp(-1.0, 1.0).acos() / PI).clamp(0.0, 1.0);
        out.push(ScalpRootSample {
            position: pos,
            normal,
            tangent,
            uv: [u, v],
            unit_dir: dir,
        });
        extra += 1;
    }

    out
}

fn build_bvh_recursive(
    vertices: &[Vec3],
    indices: &[[u32; 3]],
    tri_order: &mut [usize],
    start: usize,
    end: usize,
    nodes: &mut Vec<ScalpBvhNode>,
) -> usize {
    let mut bounds = Aabb3::empty();
    for &tri_idx in &tri_order[start..end] {
        let tri = indices[tri_idx];
        bounds.expand_point(vertices[tri[0] as usize]);
        bounds.expand_point(vertices[tri[1] as usize]);
        bounds.expand_point(vertices[tri[2] as usize]);
    }
    let count = end - start;
    let node_idx = nodes.len();
    nodes.push(ScalpBvhNode {
        bounds,
        first_or_left: start,
        count_or_right: count,
        is_leaf: true,
    });
    if count <= 4 {
        return node_idx;
    }
    let ext = bounds.extents();
    let axis = if ext.x >= ext.y && ext.x >= ext.z {
        0
    } else if ext.y >= ext.z {
        1
    } else {
        2
    };
    tri_order[start..end].sort_by(|&ia, &ib| {
        let ta = indices[ia];
        let tb = indices[ib];
        let ca = (vertices[ta[0] as usize].axis(axis)
            + vertices[ta[1] as usize].axis(axis)
            + vertices[ta[2] as usize].axis(axis))
            / 3.0;
        let cb = (vertices[tb[0] as usize].axis(axis)
            + vertices[tb[1] as usize].axis(axis)
            + vertices[tb[2] as usize].axis(axis))
            / 3.0;
        ca.total_cmp(&cb)
    });
    let mid = start + count / 2;
    let left = build_bvh_recursive(vertices, indices, tri_order, start, mid, nodes);
    let right = build_bvh_recursive(vertices, indices, tri_order, mid, end, nodes);
    nodes[node_idx] = ScalpBvhNode {
        bounds,
        first_or_left: left,
        count_or_right: right,
        is_leaf: false,
    };
    node_idx
}

fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    if !p.is_finite() || !a.is_finite() || !b.is_finite() || !c.is_finite() {
        return if a.is_finite() { a } else { Vec3::ZERO };
    }
    let ab = b.sub(a);
    let ac = c.sub(a);
    let ap = p.sub(a);
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p.sub(b);
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let denom = d1 - d3;
        if !denom.is_finite() || denom.abs() <= 1.0e-12 {
            return a;
        }
        let v = d1 / denom;
        return a.add(ab.scale(v));
    }
    let cp = p.sub(c);
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let denom = d2 - d6;
        if !denom.is_finite() || denom.abs() <= 1.0e-12 {
            return a;
        }
        let w = d2 / denom;
        return a.add(ac.scale(w));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let denom = (d4 - d3) + (d5 - d6);
        if !denom.is_finite() || denom.abs() <= 1.0e-12 {
            return b;
        }
        let w = (d4 - d3) / denom;
        return b.add(c.sub(b).scale(w));
    }
    let denom = va + vb + vc;
    if !denom.is_finite() || denom.abs() <= 1.0e-12 {
        return a;
    }
    let v = vb / denom;
    let w = vc / denom;
    let out = a.add(ab.scale(v)).add(ac.scale(w));
    if out.is_finite() { out } else { a }
}
