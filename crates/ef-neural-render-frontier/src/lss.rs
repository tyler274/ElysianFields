//! Linear Swept Spheres (LSS) primitives for hair strands and hosiery cords,
//! with exact axis-aligned bounds and analytical ray-LSS intersection.

use ef_cloth_hair_sim::{HairStrand, HosieryPreset, SimulationArenaBudget};
use ef_render_pathtrace::{Aabb, Ray, Vec3};
use serde::{Deserialize, Serialize};

use crate::FrontierError;

const EPS_LEN: f32 = 1.0e-6;
const EPS_QUAD: f32 = 1.0e-9;

/// Hard upper bound on generated hosiery-cord LSS primitives per call.
pub const MAX_LSS_HOSIERY_CORDS: usize = 65_536;

/// Single Linear Swept Sphere primitive defined by two endpoints and radii.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LssSegment {
    /// Segment start center in world space.
    pub p0: [f32; 3],
    /// Non-negative sphere radius at `p0`.
    pub r0: f32,
    /// Segment end center in world space.
    pub p1: [f32; 3],
    /// Non-negative sphere radius at `p1`.
    pub r1: f32,
    /// Stable strand or cord identifier.
    pub strand_id: u32,
}

impl LssSegment {
    /// Validate that both endpoints are finite and both radii are finite and non-negative.
    pub fn validate(&self) -> Result<(), FrontierError> {
        if self.p0.iter().any(|v| !v.is_finite()) || self.p1.iter().any(|v| !v.is_finite()) {
            return Err(FrontierError::NonFiniteInput(
                "lss segment endpoints must be finite",
            ));
        }
        if !self.r0.is_finite() || !self.r1.is_finite() || self.r0 < 0.0 || self.r1 < 0.0 {
            return Err(FrontierError::InvalidConfig(
                "lss segment radii must be finite and non-negative",
            ));
        }
        Ok(())
    }

    /// Compute the exact tight world-space [`Aabb`] enclosing this swept-sphere segment.
    pub fn aabb(&self) -> Result<Aabb, FrontierError> {
        self.validate()?;
        let min_x = (self.p0[0] - self.r0).min(self.p1[0] - self.r1);
        let min_y = (self.p0[1] - self.r0).min(self.p1[1] - self.r1);
        let min_z = (self.p0[2] - self.r0).min(self.p1[2] - self.r1);
        let max_x = (self.p0[0] + self.r0).max(self.p1[0] + self.r1);
        let max_y = (self.p0[1] + self.r0).max(self.p1[1] + self.r1);
        let max_z = (self.p0[2] + self.r0).max(self.p1[2] + self.r1);
        if [min_x, min_y, min_z, max_x, max_y, max_z]
            .iter()
            .any(|v| !v.is_finite())
        {
            return Err(FrontierError::NonFiniteOutput(
                "lss aabb bounds overflowed to non-finite",
            ));
        }
        Ok(Aabb {
            min: Vec3::new(min_x, min_y, min_z),
            max: Vec3::new(max_x, max_y, max_z),
        })
    }
}

/// Closest analytical intersection between a ray and an [`LssSegment`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LssHit {
    /// Hit distance `t` in the input ray's parameter space (`[ray.t_min, ray.t_max]`).
    pub t: f32,
    /// Tangent-sphere interpolation parameter along the medial axis in `[0.0, 1.0]`.
    pub param_s: f32,
    /// Unit outward surface normal at the hit point.
    pub normal: [f32; 3],
    /// Identifier of the intersected strand or cord.
    pub strand_id: u32,
}

/// Intersect `ray` against the exact swept-sphere surface of `segment`.
///
/// Tests both spherical endcaps plus the exact canal-surface envelope between them,
/// returning the nearest valid hit within `[ray.t_min, ray.t_max]`.
pub fn intersect_ray_lss(segment: &LssSegment, ray: &Ray) -> Result<Option<LssHit>, FrontierError> {
    segment.validate()?;
    if !ray.origin.is_finite()
        || !ray.dir.is_finite()
        || !ray.t_min.is_finite()
        || !ray.t_max.is_finite()
        || ray.t_max < ray.t_min
    {
        return Err(FrontierError::NonFiniteInput(
            "lss ray parameters must be finite with t_max >= t_min",
        ));
    }

    let dir_len = ray.dir.length();
    if !dir_len.is_finite() || dir_len <= EPS_LEN {
        return Err(FrontierError::InvalidConfig(
            "lss ray direction must have non-zero length",
        ));
    }
    let inv_len = 1.0 / dir_len;
    let d = ray.dir.scale(inv_len);
    let o = ray.origin;
    let p0 = Vec3::new(segment.p0[0], segment.p0[1], segment.p0[2]);
    let p1 = Vec3::new(segment.p1[0], segment.p1[1], segment.p1[2]);
    let ba = p1 - p0;
    let ba_len_sq = ba.length_sq();
    let dr = segment.r1 - segment.r0;

    let mut best: Option<LssHit> = None;

    let consider = |best: &mut Option<LssHit>, tau: f32, s: f32| {
        let t = tau * inv_len;
        if !t.is_finite() || t < ray.t_min || t > ray.t_max {
            return;
        }
        if best.is_some_and(|prev| t >= prev.t) {
            return;
        }
        let hit_pt = o + d.scale(tau);
        let center = p0 + ba.scale(s);
        let normal_vec = (hit_pt - center).normalize();
        let normal = if normal_vec.length_sq() > EPS_LEN * EPS_LEN {
            [normal_vec.x, normal_vec.y, normal_vec.z]
        } else {
            [-d.x, -d.y, -d.z]
        };
        *best = Some(LssHit {
            t,
            param_s: s.clamp(0.0, 1.0),
            normal,
            strand_id: segment.strand_id,
        });
    };

    // Endcap sphere tests.
    for tau in sphere_roots(o, d, p0, segment.r0) {
        consider(&mut best, tau, 0.0);
    }
    for tau in sphere_roots(o, d, p1, segment.r1) {
        consider(&mut best, tau, 1.0);
    }

    // Canal-surface envelope test (only when neither endcap encloses the other).
    let alpha = ba_len_sq - dr * dr;
    if ba_len_sq > EPS_LEN * EPS_LEN && alpha > EPS_QUAD {
        let oc = o - p0;
        let inv_alpha = 1.0 / alpha;
        let s0 = (oc.dot(ba) + segment.r0 * dr) * inv_alpha;
        let s1 = d.dot(ba) * inv_alpha;

        let v0 = oc - ba.scale(s0);
        let v1 = d - ba.scale(s1);
        let ra0 = segment.r0 + s0 * dr;
        let ra1 = s1 * dr;

        let a = v1.dot(v1) - ra1 * ra1;
        let b = v0.dot(v1) - ra0 * ra1;
        let c = v0.dot(v0) - ra0 * ra0;

        for tau in solve_quadratic_half_b(a, b, c) {
            let s = s0 + tau * s1;
            if (0.0..=1.0).contains(&s) {
                consider(&mut best, tau, s);
            }
        }
    }

    Ok(best)
}

/// Convert `ef-cloth-hair-sim` hair strands into tapered [`LssSegment`]s while enforcing
/// `budget.max_hair_nodes` fail-closed.
pub fn build_lss_from_cloth_hair_budget(
    budget: &SimulationArenaBudget,
    strands: &[HairStrand],
    root_radius: f32,
    tip_radius: f32,
) -> Result<Vec<LssSegment>, FrontierError> {
    if !root_radius.is_finite() || !tip_radius.is_finite() || root_radius < 0.0 || tip_radius < 0.0
    {
        return Err(FrontierError::InvalidConfig(
            "lss hair radii must be finite and non-negative",
        ));
    }

    let total_nodes = strands
        .iter()
        .try_fold(0_usize, |acc, strand| acc.checked_add(strand.nodes.len()))
        .ok_or(FrontierError::BudgetExceeded {
            resource: "hair_nodes",
            requested: usize::MAX,
            limit: budget.max_hair_nodes,
        })?;
    budget.validate_hair_nodes(total_nodes)?;

    let mut segments = Vec::with_capacity(
        strands
            .iter()
            .map(|s| s.nodes.len().saturating_sub(1))
            .fold(0_usize, usize::saturating_add),
    );

    for (strand_idx, strand) in strands.iter().enumerate() {
        let count = strand.nodes.len();
        if count < 2 {
            continue;
        }
        let denom = (count - 1) as f32;
        let strand_id = u32::try_from(strand_idx).unwrap_or(u32::MAX);
        for seg_idx in 0..(count - 1) {
            let t0 = seg_idx as f32 / denom;
            let t1 = (seg_idx + 1) as f32 / denom;
            let seg = LssSegment {
                p0: strand.nodes[seg_idx].pos,
                r0: lerp(root_radius, tip_radius, t0),
                p1: strand.nodes[seg_idx + 1].pos,
                r1: lerp(root_radius, tip_radius, t1),
                strand_id,
            };
            seg.validate()?;
            segments.push(seg);
        }
    }

    Ok(segments)
}

/// Build parallel vertical hosiery-cord [`LssSegment`]s calibrated from an [`HosieryPreset`].
pub fn build_lss_hosiery_cords(
    preset: HosieryPreset,
    origin: [f32; 3],
    length: f32,
    cord_count: usize,
    strand_id_base: u32,
) -> Result<Vec<LssSegment>, FrontierError> {
    if origin.iter().any(|v| !v.is_finite()) || !length.is_finite() || length <= 0.0 {
        return Err(FrontierError::InvalidConfig(
            "hosiery cord origin must be finite and length positive",
        ));
    }
    if cord_count == 0 {
        return Err(FrontierError::InvalidConfig(
            "hosiery cord_count must be positive",
        ));
    }
    if cord_count > MAX_LSS_HOSIERY_CORDS {
        return Err(FrontierError::BudgetExceeded {
            resource: "hosiery_cords",
            requested: cord_count,
            limit: MAX_LSS_HOSIERY_CORDS,
        });
    }
    let optical = preset.optical_params();
    let radius_m = (optical.cord_radius_mm * 0.001).max(1.0e-5);
    let pitch_m = (optical.lattice_pitch_mm * 0.001).max(radius_m * 2.0);

    let mut segments = Vec::with_capacity(cord_count);
    for idx in 0..cord_count {
        let offset_x = idx as f32 * pitch_m;
        let seg = LssSegment {
            p0: [origin[0] + offset_x, origin[1], origin[2]],
            r0: radius_m,
            p1: [origin[0] + offset_x, origin[1] + length, origin[2]],
            r1: radius_m,
            strand_id: strand_id_base.saturating_add(u32::try_from(idx).unwrap_or(u32::MAX)),
        };
        seg.validate()?;
        segments.push(seg);
    }
    Ok(segments)
}

fn sphere_roots(origin: Vec3, dir: Vec3, center: Vec3, radius: f32) -> [f32; 2] {
    let oc = origin - center;
    let b = oc.dot(dir);
    let c = oc.length_sq() - radius * radius;
    solve_quadratic_half_b(1.0, b, c)
}

fn solve_quadratic_half_b(a: f32, b: f32, c: f32) -> [f32; 2] {
    if a.abs() <= EPS_QUAD {
        if b.abs() <= EPS_QUAD {
            return [f32::NAN, f32::NAN];
        }
        return [-c / (2.0 * b), f32::NAN];
    }
    let disc = b * b - a * c;
    if disc < 0.0 || !disc.is_finite() {
        return [f32::NAN, f32::NAN];
    }
    let sqrt_d = disc.sqrt();
    let inv_a = 1.0 / a;
    [(-b - sqrt_d) * inv_a, (-b + sqrt_d) * inv_a]
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
