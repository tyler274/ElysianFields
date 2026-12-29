//! Offset Geometric Contact (OGC) collision model.
//!
//! Implements the volumetric primitive offsetting, localized per-vertex
//! displacement bounds, orthogonal contact forces, and penetration-free
//! projection of **Chen et al. (SIGGRAPH 2025), "Offset Geometric Contact"**.
//!
//! Tight garments and stacked cloth layers maintain strictly positive shell
//! separation (`signed_distance >= 0`) against capsules, spheres, planes, and
//! triangles without requiring expensive global CCD synchronization.

use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

const MIN_NORMAL_LEN: f32 = 1e-6;
/// Maximum orthogonal projection passes permitted per [`OgcSolver::project_penetration_free`] call.
pub const MAX_OGC_PROJECTION_ITERATIONS: u32 = 64;

#[inline]
fn sanitize_friction(friction: f32) -> f32 {
    if friction.is_finite() {
        friction.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_nonneg_finite(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// Volumetric offset primitive used by OGC contact queries and projection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OgcObstacle {
    /// Capsule volume between endpoints `a` and `b` with core `radius` and OGC `offset`.
    Capsule {
        /// Stable primitive identifier for deterministic contact ordering.
        id: u64,
        /// Start endpoint (world space, meters).
        a: Vec3,
        /// End endpoint (world space, meters).
        b: Vec3,
        /// Core capsule radius (meters).
        radius: f32,
        /// Additional OGC shell offset margin (meters).
        offset: f32,
        /// Layer ordinal for garment stacking.
        layer: u32,
        /// Coulomb tangential friction coefficient `[0, 1]`.
        friction: f32,
    },
    /// Sphere volume with core `radius` and OGC `offset`.
    Sphere {
        /// Stable primitive identifier.
        id: u64,
        /// Sphere center (world space, meters).
        center: Vec3,
        /// Core sphere radius (meters).
        radius: f32,
        /// Additional OGC shell offset margin (meters).
        offset: f32,
        /// Layer ordinal for garment stacking.
        layer: u32,
        /// Coulomb tangential friction coefficient.
        friction: f32,
    },
    /// Half-space plane passing through `point` with outward unit `normal`.
    Plane {
        /// Stable primitive identifier.
        id: u64,
        /// Anchor point on the plane.
        point: Vec3,
        /// Outward unit normal.
        normal: Vec3,
        /// Additional OGC shell offset margin (meters).
        offset: f32,
        /// Layer ordinal.
        layer: u32,
        /// Coulomb tangential friction coefficient.
        friction: f32,
    },
    /// Offset triangle slab with half-thickness and shell offset.
    Triangle {
        /// Stable primitive identifier.
        id: u64,
        /// Vertex 0.
        a: Vec3,
        /// Vertex 1.
        b: Vec3,
        /// Vertex 2.
        c: Vec3,
        /// Core half-thickness (meters).
        thickness: f32,
        /// Additional OGC shell offset margin (meters).
        offset: f32,
        /// Layer ordinal.
        layer: u32,
        /// Coulomb tangential friction coefficient.
        friction: f32,
    },
}

impl OgcObstacle {
    /// Returns the stable primitive identifier.
    #[must_use]
    pub const fn id(&self) -> u64 {
        match self {
            Self::Capsule { id, .. }
            | Self::Sphere { id, .. }
            | Self::Plane { id, .. }
            | Self::Triangle { id, .. } => *id,
        }
    }

    /// Evaluates the closest orthogonal contact against this obstacle's offset surface.
    ///
    /// Returns `signed_distance < 0.0` when `point` penetrates inside `radius + offset + extra_offset`.
    #[must_use]
    pub fn query_point(&self, point: Vec3, extra_offset: f32) -> Option<OgcContact> {
        if !point.is_finite() {
            return None;
        }
        let extra = sanitize_nonneg_finite(extra_offset);
        match *self {
            Self::Capsule {
                id,
                a,
                b,
                radius,
                offset,
                layer,
                friction,
            } => {
                if !a.is_finite() || !b.is_finite() {
                    return None;
                }
                let closest = closest_point_on_segment(point, a, b);
                let delta = point - closest;
                let dist = delta.length();
                let normal = if dist.is_finite() && dist > MIN_NORMAL_LEN {
                    delta / dist
                } else {
                    // Deterministic orthogonal normal when vertex sits on capsule centerline.
                    orthogonal_fallback_normal(b - a)
                };
                let shell = sanitize_nonneg_finite(radius) + sanitize_nonneg_finite(offset) + extra;
                let signed_distance = dist - shell;
                if !signed_distance.is_finite() {
                    return None;
                }
                Some(OgcContact {
                    obstacle_id: id,
                    normal,
                    signed_distance,
                    contact_point: closest + normal * shell,
                    friction: sanitize_friction(friction),
                    layer,
                })
            }
            Self::Sphere {
                id,
                center,
                radius,
                offset,
                layer,
                friction,
            } => {
                if !center.is_finite() {
                    return None;
                }
                let delta = point - center;
                let dist = delta.length();
                let normal = if dist.is_finite() && dist > MIN_NORMAL_LEN {
                    delta / dist
                } else {
                    Vec3::Y
                };
                let shell = sanitize_nonneg_finite(radius) + sanitize_nonneg_finite(offset) + extra;
                let signed_distance = dist - shell;
                if !signed_distance.is_finite() {
                    return None;
                }
                Some(OgcContact {
                    obstacle_id: id,
                    normal,
                    signed_distance,
                    contact_point: center + normal * shell,
                    friction: sanitize_friction(friction),
                    layer,
                })
            }
            Self::Plane {
                id,
                point: plane_pt,
                normal,
                offset,
                layer,
                friction,
            } => {
                if !plane_pt.is_finite() {
                    return None;
                }
                let n = normal.try_normalize().unwrap_or(Vec3::Y);
                let shell = sanitize_nonneg_finite(offset) + extra;
                let signed_distance = (point - plane_pt).dot(n) - shell;
                if !signed_distance.is_finite() {
                    return None;
                }
                Some(OgcContact {
                    obstacle_id: id,
                    normal: n,
                    signed_distance,
                    contact_point: point - n * signed_distance,
                    friction: sanitize_friction(friction),
                    layer,
                })
            }
            Self::Triangle {
                id,
                a,
                b,
                c,
                thickness,
                offset,
                layer,
                friction,
            } => {
                if !a.is_finite() || !b.is_finite() || !c.is_finite() {
                    return None;
                }
                let closest = closest_point_on_triangle(point, a, b, c);
                let delta = point - closest;
                let dist = delta.length();
                let face_normal = (b - a).cross(c - a).try_normalize().unwrap_or(Vec3::Y);
                let normal = if dist.is_finite() && dist > MIN_NORMAL_LEN {
                    delta / dist
                } else {
                    face_normal
                };
                let shell =
                    sanitize_nonneg_finite(thickness) + sanitize_nonneg_finite(offset) + extra;
                let signed_distance = dist - shell;
                if !signed_distance.is_finite() {
                    return None;
                }
                Some(OgcContact {
                    obstacle_id: id,
                    normal,
                    signed_distance,
                    contact_point: closest + normal * shell,
                    friction: sanitize_friction(friction),
                    layer,
                })
            }
        }
    }
}

/// Result of a single OGC orthogonal point-vs-offset-volume contact query.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OgcContact {
    /// Source primitive identifier.
    pub obstacle_id: u64,
    /// Outward unit contact normal.
    pub normal: Vec3,
    /// Signed distance to the offset surface (`< 0.0` indicates penetration).
    pub signed_distance: f32,
    /// Projected point resting on the offset surface.
    pub contact_point: Vec3,
    /// Friction coefficient copied from the obstacle.
    pub friction: f32,
    /// Layer ordinal of the obstacle.
    pub layer: u32,
}

/// Configuration for the Offset Geometric Contact solver.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OgcConfig {
    /// Default additional shell offset applied to vertices (meters).
    pub default_offset: f32,
    /// Fraction of nearest clearance used as the localized displacement trust region.
    pub trust_region_fraction: f32,
    /// Minimum local displacement budget even when touching an obstacle (meters).
    pub min_trust_region: f32,
    /// Relative barrier weight passed into AVBD vertex block solves.
    pub barrier_weight: f32,
    /// Maximum orthogonal projection passes per step to guarantee penetration-free output.
    pub projection_iterations: u32,
    /// Default contact friction for layered cloth self-contact.
    pub self_contact_friction: f32,
}

impl Default for OgcConfig {
    fn default() -> Self {
        Self {
            default_offset: 0.002,
            trust_region_fraction: 0.45,
            min_trust_region: 0.004,
            barrier_weight: 1.0,
            projection_iterations: 4,
            self_contact_friction: 0.25,
        }
    }
}

/// Summary telemetry from an OGC projection pass.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct OgcProjectionStats {
    /// Number of active point-vs-obstacle penetrations detected before projection.
    pub active_contact_count: usize,
    /// Worst penetration depth detected before projection (meters, `>= 0.0`).
    pub max_penetration_before: f32,
    /// Worst residual penetration depth after projection (meters, `>= 0.0`).
    pub max_penetration_after: f32,
    /// Number of layered self-contact separations applied.
    pub self_contact_resolutions: usize,
    /// Minimum localized trust-region bound across vertices (meters).
    pub min_displacement_bound: f32,
}

/// Stateless/reusable OGC contact solver.
#[derive(Debug, Clone, Default)]
pub struct OgcSolver {
    /// Configuration parameters.
    pub config: OgcConfig,
}

impl OgcSolver {
    /// Creates a new OGC solver with the supplied configuration.
    #[must_use]
    pub const fn new(config: OgcConfig) -> Self {
        Self { config }
    }

    /// Computes conservative localized per-vertex displacement bounds from the
    /// nearest obstacle offset surface (OGC trust region without global CCD).
    #[must_use]
    pub fn compute_displacement_bounds(
        &self,
        positions: &[Vec3],
        obstacles: &[OgcObstacle],
    ) -> Vec<f32> {
        let frac = if self.config.trust_region_fraction.is_finite() {
            self.config.trust_region_fraction.clamp(0.05, 0.95)
        } else {
            0.45
        };
        let floor = if self.config.min_trust_region.is_finite() {
            self.config.min_trust_region.max(0.0)
        } else {
            0.0
        };
        positions
            .iter()
            .map(|&p| {
                let mut min_dist = f32::INFINITY;
                for obs in obstacles {
                    if let Some(c) = obs.query_point(p, self.config.default_offset) {
                        min_dist = min_dist.min(c.signed_distance.max(0.0));
                    }
                }
                if min_dist.is_finite() {
                    (min_dist * frac).max(floor)
                } else {
                    f32::INFINITY
                }
            })
            .collect()
    }

    /// Clamps per-vertex displacements to their OGC localized trust region.
    pub fn clamp_displacements(positions: &mut [Vec3], prev_positions: &[Vec3], bounds: &[f32]) {
        let count = positions.len().min(prev_positions.len()).min(bounds.len());
        for i in 0..count {
            if !prev_positions[i].is_finite() {
                continue;
            }
            if !positions[i].is_finite() {
                positions[i] = prev_positions[i];
                continue;
            }
            let max_d = bounds[i];
            if !max_d.is_finite() {
                continue;
            }
            let delta = positions[i] - prev_positions[i];
            let len = delta.length();
            if len.is_finite() && len > max_d && len > MIN_NORMAL_LEN {
                positions[i] = prev_positions[i] + delta * (max_d / len);
            }
        }
    }

    /// Applies orthogonal offset projection guaranteeing zero vertices penetrate
    /// below any obstacle's offset surface (subject to `hard_pinned` mask).
    ///
    /// Also applies Coulomb tangential friction relative to `prev_positions`.
    pub fn project_penetration_free(
        &self,
        positions: &mut [Vec3],
        prev_positions: &[Vec3],
        hard_pinned: &[bool],
        obstacles: &[OgcObstacle],
        out_contacts: &mut Vec<OgcContact>,
    ) -> OgcProjectionStats {
        out_contacts.clear();
        if positions.is_empty() || obstacles.is_empty() {
            return OgcProjectionStats::default();
        }

        let bounds = self.compute_displacement_bounds(prev_positions, obstacles);
        let min_displacement_bound = bounds
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .fold(f32::INFINITY, f32::min);

        let mut max_penetration_before: f32 = 0.0;
        let mut active_contact_count: usize = 0;

        // First measure violations before projection (deterministic order).
        for (vi, &p) in positions.iter().enumerate() {
            if hard_pinned.get(vi).copied().unwrap_or(false) {
                continue;
            }
            for obs in obstacles {
                if let Some(contact) = obs.query_point(p, self.config.default_offset)
                    && contact.signed_distance < 0.0
                {
                    max_penetration_before = max_penetration_before.max(-contact.signed_distance);
                    active_contact_count += 1;
                    out_contacts.push(contact);
                }
            }
        }

        // Iterated orthogonal offset projection.
        let passes = self
            .config
            .projection_iterations
            .clamp(1, MAX_OGC_PROJECTION_ITERATIONS);
        for _ in 0..passes {
            for (vi, pos) in positions.iter_mut().enumerate() {
                if hard_pinned.get(vi).copied().unwrap_or(false) {
                    continue;
                }
                let prev = prev_positions.get(vi).copied().unwrap_or(*pos);
                for obs in obstacles {
                    if let Some(contact) = obs.query_point(*pos, self.config.default_offset)
                        && contact.signed_distance < 0.0
                    {
                        let push = -contact.signed_distance;
                        let mut next = *pos + contact.normal * push;
                        // Tangential friction damping against previous position.
                        let disp = next - prev;
                        let normal_comp = contact.normal * disp.dot(contact.normal);
                        let tangent_comp = disp - normal_comp;
                        let damp = (1.0 - contact.friction * 0.5).clamp(0.0, 1.0);
                        next = prev + normal_comp + tangent_comp * damp;
                        // Re-enforce exact non-penetration along the orthogonal normal.
                        if let Some(check) = obs.query_point(next, self.config.default_offset)
                            && check.signed_distance < 0.0
                        {
                            next += check.normal * (-check.signed_distance);
                        }
                        *pos = next;
                    }
                }
            }
        }

        // Measure worst residual penetration after projection.
        let mut max_penetration_after: f32 = 0.0;
        for (vi, &p) in positions.iter().enumerate() {
            if hard_pinned.get(vi).copied().unwrap_or(false) {
                continue;
            }
            for obs in obstacles {
                if let Some(contact) = obs.query_point(p, self.config.default_offset)
                    && contact.signed_distance < 0.0
                {
                    max_penetration_after = max_penetration_after.max(-contact.signed_distance);
                }
            }
        }

        OgcProjectionStats {
            active_contact_count,
            max_penetration_before,
            max_penetration_after,
            self_contact_resolutions: 0,
            min_displacement_bound: if min_displacement_bound.is_finite() {
                min_displacement_bound
            } else {
                0.0
            },
        }
    }

    /// Resolves orthogonal separation between two stacked cloth layers using OGC
    /// vertex-vs-triangle offset volumes.
    ///
    /// Guarantees vertices of the `outer` layer stay at least `min_separation`
    /// away from triangles of the `inner` layer along triangle normals.
    pub fn resolve_layered_cloth_contact(
        &self,
        inner_positions: &[Vec3],
        inner_triangles: &[[usize; 3]],
        outer_positions: &mut [Vec3],
        outer_pinned: &[bool],
        min_separation: f32,
    ) -> usize {
        let sep = min_separation.max(0.0);
        let mut resolutions = 0usize;
        for (vi, pos) in outer_positions.iter_mut().enumerate() {
            if outer_pinned.get(vi).copied().unwrap_or(false) {
                continue;
            }
            for tri in inner_triangles {
                let Some(&a) = inner_positions.get(tri[0]) else {
                    continue;
                };
                let Some(&b) = inner_positions.get(tri[1]) else {
                    continue;
                };
                let Some(&c) = inner_positions.get(tri[2]) else {
                    continue;
                };
                let closest = closest_point_on_triangle(*pos, a, b, c);
                let delta = *pos - closest;
                let dist = delta.length();
                if dist < sep {
                    let normal = if dist > MIN_NORMAL_LEN {
                        delta / dist
                    } else {
                        (b - a).cross(c - a).try_normalize().unwrap_or(Vec3::Y)
                    };
                    *pos = closest + normal * sep;
                    resolutions += 1;
                }
            }
        }
        resolutions
    }
}

/// Closest point on segment `[a, b]` to point `p`.
#[must_use]
pub fn closest_point_on_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    if !p.is_finite() || !a.is_finite() || !b.is_finite() {
        return if a.is_finite() { a } else { Vec3::ZERO };
    }
    let ab = b - a;
    let ab_sq = ab.length_squared();
    if !ab_sq.is_finite() || ab_sq <= 1e-12 {
        return a;
    }
    let t = (p - a).dot(ab) / ab_sq;
    if !t.is_finite() {
        return a;
    }
    a + ab * t.clamp(0.0, 1.0)
}

/// Closest point on triangle `(a, b, c)` to point `p` (Ericson Voronoi regions).
#[must_use]
pub fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    if !p.is_finite() || !a.is_finite() || !b.is_finite() || !c.is_finite() {
        return if a.is_finite() { a } else { Vec3::ZERO };
    }
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let denom = d1 - d3;
        if !denom.is_finite() || denom.abs() <= 1e-12 {
            return a;
        }
        let v = d1 / denom;
        return a + ab * v;
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let denom = d2 - d6;
        if !denom.is_finite() || denom.abs() <= 1e-12 {
            return a;
        }
        let w = d2 / denom;
        return a + ac * w;
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let denom = (d4 - d3) + (d5 - d6);
        if !denom.is_finite() || denom.abs() <= 1e-12 {
            return b;
        }
        let w = (d4 - d3) / denom;
        return b + (c - b) * w;
    }

    let denom = va + vb + vc;
    if !denom.is_finite() || denom.abs() <= 1e-12 {
        return a;
    }
    let inv_denom = 1.0 / denom;
    let v = vb * inv_denom;
    let w = vc * inv_denom;
    let out = a + ab * v + ac * w;
    if out.is_finite() { out } else { a }
}

fn orthogonal_fallback_normal(axis: Vec3) -> Vec3 {
    let dir = axis.try_normalize().unwrap_or(Vec3::Y);
    let ref_vec = if dir.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
    dir.cross(ref_vec).try_normalize().unwrap_or(Vec3::X)
}
