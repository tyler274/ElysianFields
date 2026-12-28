//! Meetpoint distance solver, three-plane intersection, and tangent-ratio
//! refractive-index angle scaling.

use crate::format::GemDesign;
use crate::geometry::{GemGeometryError, GemVec3Ext, Vec3, facet_normal};

/// Computes the exact half-space distance `d = dot(n, v)` so the plane with outward
/// unit normal `normal` passes through `meet_vertex`.
#[must_use]
pub fn solve_meetpoint_distance(normal: Vec3, meet_vertex: Vec3) -> f64 {
    normal.normalized().dot(meet_vertex)
}

/// Solves the exact intersection point of three half-space planes `(n_i, d_i)`.
///
/// Returns `None` when the normals are coplanar or nearly parallel.
#[must_use]
pub fn solve_three_plane_vertex(p0: (Vec3, f64), p1: (Vec3, f64), p2: (Vec3, f64)) -> Option<Vec3> {
    let (n0, d0) = (p0.0.normalized(), p0.1);
    let (n1, d1) = (p1.0.normalized(), p1.1);
    let (n2, d2) = (p2.0.normalized(), p2.1);

    let c12 = n1.cross(n2);
    let det = n0.dot(c12);
    if det.abs() < 1.0e-12 || !det.is_finite() {
        return None;
    }
    let c20 = n2.cross(n0);
    let c01 = n0.cross(n1);
    Some((c12.scale(d0) + c20.scale(d1) + c01.scale(d2)).scale(1.0 / det))
}

/// Scales a cutting angle from `source_ri` to `target_ri` using the gemcutting
/// tangent-ratio rule: `tan(theta') = tan(theta) * (source_ri / target_ri)`.
///
/// Preserves `0.0` (table/culet), `+-90.0` (girdle), and sign (crown vs. pavilion).
#[must_use]
pub fn tangent_ratio_scale_angle(angle_deg: f64, source_ri: f64, target_ri: f64) -> f64 {
    if !angle_deg.is_finite() || !source_ri.is_finite() || !target_ri.is_finite() {
        return 0.0;
    }
    let abs_angle = angle_deg.abs();
    if abs_angle < 1.0e-6 || abs_angle >= 89.999 {
        return angle_deg;
    }
    let src = source_ri.clamp(1.0, 5.0);
    let dst = target_ri.clamp(1.0, 5.0);
    let ratio = src / dst;
    let scaled_rad = (abs_angle.to_radians().tan() * ratio).atan();
    let scaled_deg = scaled_rad.to_degrees().clamp(1.0, 89.5);
    if angle_deg.is_sign_negative() {
        -scaled_deg
    } else {
        scaled_deg
    }
}

/// Returns a copy of `design` with non-table, non-girdle angles rescaled to `target_ri`.
pub fn rescale_design_for_ri(
    design: &GemDesign,
    target_ri: f64,
) -> Result<GemDesign, GemGeometryError> {
    if !(1.0..=5.0).contains(&target_ri) || !target_ri.is_finite() {
        return Err(GemGeometryError::InvalidRefractiveIndex(
            target_ri.to_string(),
        ));
    }
    let mut scaled = design.clone();
    let source_ri = design.refractive_index.clamp(1.0, 5.0);
    for tier in &mut scaled.tiers {
        let old_abs = tier.angle_deg.abs();
        let new_angle = tangent_ratio_scale_angle(tier.angle_deg, source_ri, target_ri);
        // Preserve horizontal girdle intersection radius when adjusting tilt.
        if old_abs > 1.0e-6 && old_abs < 89.5 {
            let old_sin = old_abs.to_radians().sin();
            let new_sin = new_angle.abs().to_radians().sin();
            if old_sin > 1.0e-6 && new_sin > 1.0e-6 {
                tier.distance *= new_sin / old_sin;
            }
        }
        tier.angle_deg = new_angle;
    }
    scaled.refractive_index = target_ri;
    Ok(scaled)
}

/// Adjusts the center distance of `tier_index` so its first facet passes through `meet_vertex`.
pub fn realign_tier_to_meetpoint(
    design: &mut GemDesign,
    tier_index: usize,
    meet_vertex: Vec3,
) -> Result<f64, GemGeometryError> {
    let tier = design
        .tiers
        .get_mut(tier_index)
        .ok_or(GemGeometryError::TierOutOfBounds(tier_index))?;
    let first_idx = tier.indices.first().copied().unwrap_or(0.0);
    let normal = facet_normal(tier.angle_deg, first_idx, design.gear, design.offset);
    let dist = solve_meetpoint_distance(normal, meet_vertex);
    tier.distance = dist;
    Ok(dist)
}
