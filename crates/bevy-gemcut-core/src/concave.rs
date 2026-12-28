//! Cylindrical concave / fantasy mandrel carving and tessellation helpers.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::geometry::{FacetPlane, GemFace, GemMesh, GemVec3Ext, Vec3, finalize_mesh};

/// Definition of a cylindrical concave mandrel used to carve curved pavilion troughs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MandrelCut {
    /// Point on the mandrel cylinder axis.
    pub axis_origin: Vec3,
    /// Unit direction vector along the mandrel cylinder axis.
    pub axis_dir: Vec3,
    /// Cylinder radius in millimeters.
    pub radius: f64,
    /// Total length along `axis_dir` centered on `axis_origin`.
    pub length: f64,
    /// Angular tessellation segment count across the concave arc.
    pub segments: usize,
    /// Tier index tagged onto emitted concave strip faces.
    pub tier_index: usize,
    /// Label assigned to carved concave faces.
    pub label: String,
}

/// Builds a cylindrical mandrel positioned tangent to a pavilion [`FacetPlane`].
#[must_use]
pub fn mandrel_for_pavilion_facet(
    plane: &FacetPlane,
    radius: f64,
    length: f64,
    segments: usize,
) -> MandrelCut {
    let n = plane.normal.normalized();
    let safe_radius = radius.max(0.05);
    let safe_len = length.max(0.1);
    let radial = Vec3::new(n.x, 0.0, n.z);
    let tangent = if radial.len() > 1.0e-6 {
        Vec3::new(-radial.z, 0.0, radial.x).normalized()
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let axis_dir = n.cross(tangent).normalized();
    // Place axis outside the plane so the cylinder scoops inward by ~35% of radius.
    let axis_origin = n.scale(plane.distance + safe_radius * 0.65);
    MandrelCut {
        axis_origin,
        axis_dir,
        radius: safe_radius,
        length: safe_len,
        segments: segments.max(4),
        tier_index: plane.tier_index,
        label: plane
            .name
            .clone()
            .unwrap_or_else(|| "ConcaveMandrel".to_string()),
    }
}

fn mandrel_frame(mandrel: &MandrelCut) -> (Vec3, Vec3, Vec3) {
    let axis = mandrel.axis_dir.normalized();
    let ref_v = if axis.y.abs() < 0.9 {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let u = ref_v.cross(axis).normalized();
    let v = axis.cross(u).normalized();
    (axis, u, v)
}

/// Tessellates the circular cross-section ring of a mandrel centered at `axis_origin`.
#[must_use]
pub fn tessellate_mandrel_cap(mandrel: &MandrelCut) -> Vec<Vec3> {
    let segs = mandrel.segments.max(4);
    let (_axis, u, v) = mandrel_frame(mandrel);
    let mut ring = Vec::with_capacity(segs);
    for i in 0..segs {
        let theta = (i as f64 / segs as f64) * 2.0 * PI;
        let offset = u.scale(theta.cos() * mandrel.radius) + v.scale(theta.sin() * mandrel.radius);
        ring.push(mandrel.axis_origin + offset);
    }
    ring
}

fn point_to_axis_dist(p: Vec3, origin: Vec3, axis: Vec3) -> (f64, f64, Vec3) {
    let rel = p - origin;
    let axial = rel.dot(axis);
    let radial = rel - axis.scale(axial);
    (axial, radial.len(), radial)
}

/// Subtracts a cylindrical concave mandrel scoop from a [`GemMesh`].
///
/// Removes faces whose vertices fall entirely inside the mandrel cylinder, keeps
/// untouched exterior faces, and inserts a tessellated concave trough patch clipped
/// to the gem's convex half-space volume.
#[must_use]
pub fn subtract_mandrel_from_mesh(mesh: &GemMesh, mandrel: &MandrelCut) -> GemMesh {
    let (axis, u, v) = mandrel_frame(mandrel);
    let half_len = mandrel.length.max(0.05) * 0.5;
    let r = mandrel.radius.max(0.02);

    let mut kept_faces: Vec<GemFace> = Vec::with_capacity(mesh.faces.len());
    for face in &mesh.faces {
        let all_inside = face.vertices.iter().all(|&p| {
            let (axial, rad, _) = point_to_axis_dist(p, mandrel.axis_origin, axis);
            axial.abs() <= half_len && rad < r
        });
        if !all_inside {
            kept_faces.push(face.clone());
        }
    }

    // Build tessellated concave trough strips on the side of the cylinder facing into the gem.
    let segs = mandrel.segments.max(4);
    let p_start = mandrel.axis_origin - axis.scale(half_len);
    let p_end = mandrel.axis_origin + axis.scale(half_len);

    let inward_dir = (-mandrel.axis_origin).normalized();
    let mut strip_faces = Vec::new();
    for i in 0..segs {
        let a0 = -PI * 0.5 + (i as f64 / segs as f64) * PI;
        let a1 = -PI * 0.5 + ((i + 1) as f64 / segs as f64) * PI;

        let dir0 = (u.scale(a0.cos()) + v.scale(a0.sin())).normalized();
        let dir1 = (u.scale(a1.cos()) + v.scale(a1.sin())).normalized();

        // Keep only the arc facing inward toward the stone interior.
        let mid_dir = (dir0 + dir1).normalized();
        let oriented_dir0 = if mid_dir.dot(inward_dir) >= 0.0 {
            dir0
        } else {
            -dir0
        };
        let oriented_dir1 = if mid_dir.dot(inward_dir) >= 0.0 {
            dir1
        } else {
            -dir1
        };

        let v00 = p_start + oriented_dir0.scale(r);
        let v01 = p_start + oriented_dir1.scale(r);
        let v11 = p_end + oriented_dir1.scale(r);
        let v10 = p_end + oriented_dir0.scale(r);

        // Clamp patch emission to the region inside or on the stone half-spaces.
        let center = (v00 + v01 + v11 + v10).scale(0.25);
        let inside_stone = mesh
            .planes
            .iter()
            .all(|pl| pl.normal.dot(center) <= pl.distance + r * 0.5);
        if !inside_stone {
            continue;
        }

        // Concave trough normal points away from the cylinder axis into the carved cavity.
        let concave_normal = -(oriented_dir0 + oriented_dir1).normalized();
        strip_faces.push(GemFace {
            vertices: vec![v00, v01, v11, v10],
            normal: concave_normal,
            tier_index: mandrel.tier_index,
            angle_deg: 0.0,
            name: Some(mandrel.label.clone()),
        });
    }

    kept_faces.extend(strip_faces);
    let max_dist = mesh
        .planes
        .iter()
        .map(|p| p.distance.abs())
        .fold(1.0_f64, f64::max);
    finalize_mesh(mesh.planes.clone(), kept_faces, max_dist * 4.0 + 10.0)
}
