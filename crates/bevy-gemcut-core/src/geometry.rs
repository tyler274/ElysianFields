//! 3D half-space geometry, symmetry expansion, Sutherland-Hodgman polyhedron
//! clipping, watertight verification, and gemological proportions.

use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::ops::{Add, Neg, Sub};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::format::{GemDesign, SymmetrySpec};

const PLANE_EPS: f64 = 1.0e-7;
const VERTEX_DEDUP_EPS: f64 = 1.0e-6;
const INDEX_DEDUP_EPS: f64 = 1.0e-5;
const WELD_SCALE: f64 = 1.0e4;

/// Errors raised during half-space polyhedron construction or meetpoint solving.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum GemGeometryError {
    #[error("design contains no facet tiers")]
    EmptyDesign,
    #[error("invalid gear value {0}")]
    InvalidGear(u32),
    #[error("invalid symmetry fold {0}")]
    InvalidSymmetryFold(u32),
    #[error("clipped polyhedron is empty or degenerate")]
    EmptyPolyhedron,
    #[error("tier index {0} out of bounds")]
    TierOutOfBounds(usize),
    #[error("target refractive index {0} must be in [1.0, 5.0]")]
    InvalidRefractiveIndex(String),
}

/// Double-precision 3D vector (`+Y` up toward crown/table, `XZ` girdle plane).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[must_use]
    pub fn dot(self, rhs: Self) -> f64 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    #[must_use]
    pub fn cross(self, rhs: Self) -> Self {
        Self {
            x: self.y * rhs.z - self.z * rhs.y,
            y: self.z * rhs.x - self.x * rhs.z,
            z: self.x * rhs.y - self.y * rhs.x,
        }
    }

    #[must_use]
    pub fn len_sq(self) -> f64 {
        self.dot(self)
    }

    #[must_use]
    pub fn len(self) -> f64 {
        self.len_sq().sqrt()
    }

    #[must_use]
    pub fn normalized(self) -> Self {
        let length = self.len();
        if length <= 1.0e-15 || !length.is_finite() {
            Self::new(0.0, 1.0, 0.0)
        } else {
            self.scale(1.0 / length)
        }
    }

    #[must_use]
    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    #[must_use]
    pub fn lerp(self, rhs: Self, t: f64) -> Self {
        Self::new(
            self.x + (rhs.x - self.x) * t,
            self.y + (rhs.y - self.y) * t,
            self.z + (rhs.z - self.z) * t,
        )
    }

    #[must_use]
    pub fn reflect(self, normal: Self) -> Self {
        self - normal.scale(2.0 * self.dot(normal))
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Neg for Vec3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// Converts `(angle_deg, index, gear, offset)` into a unit outward half-space normal.
///
/// Convention:
/// - `+Y` points straight up through the table (`angle_deg = +0.0` -> `(0, +1, 0)`).
/// - `XZ` is the horizontal girdle plane (`angle_deg = +-90.0` -> `(cos(phi), 0, sin(phi))`).
/// - Negative angles (including `-0.0`) face downward into the pavilion hemisphere.
#[must_use]
pub fn facet_normal(angle_deg: f64, index: f64, gear: u32, offset: f64) -> Vec3 {
    let safe_gear = f64::from(gear.max(1));
    let phi = ((index + offset) / safe_gear) * TAU;
    let clamped_angle = angle_deg.clamp(-90.0, 90.0);
    let theta = clamped_angle.abs().to_radians();
    let sin_t = theta.sin();
    let cos_t = theta.cos();
    let y_sign = if clamped_angle.is_sign_negative() {
        -1.0
    } else {
        1.0
    };
    Vec3::new(sin_t * phi.cos(), y_sign * cos_t, sin_t * phi.sin()).normalized()
}

/// Expands a tier's base indices across rotational and mirror symmetry.
#[must_use]
pub fn expand_symmetry_indices(indices: &[f64], symmetry: SymmetrySpec, gear: u32) -> Vec<f64> {
    let gear_f = f64::from(gear.max(1));
    let fold = symmetry.fold.max(1);
    let sector = gear_f / f64::from(fold);

    let mut expanded = Vec::with_capacity(indices.len() * fold as usize * 2);
    for &base in indices {
        for k in 0..fold {
            let shifted = (base + f64::from(k) * sector).rem_euclid(gear_f);
            expanded.push(shifted);
            if symmetry.mirror {
                let mirrored = (gear_f - shifted).rem_euclid(gear_f);
                expanded.push(mirrored);
            }
        }
    }

    expanded.sort_by(f64::total_cmp);
    let mut deduped: Vec<f64> = Vec::with_capacity(expanded.len());
    for val in expanded {
        let dup_prev = deduped
            .last()
            .is_some_and(|prev| (val - *prev).abs() < INDEX_DEDUP_EPS);
        let dup_wrap = deduped
            .first()
            .is_some_and(|first| ((val - gear_f) - *first).abs() < INDEX_DEDUP_EPS);
        if !dup_prev && !dup_wrap {
            deduped.push(val);
        }
    }
    deduped
}

/// Oriented half-space plane `dot(normal, p) <= distance`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FacetPlane {
    pub normal: Vec3,
    pub distance: f64,
    pub tier_index: usize,
    pub facet_index: f64,
    pub angle_deg: f64,
    pub name: Option<String>,
}

/// Expands every cutting tier in `design` into oriented half-space planes.
#[must_use]
pub fn build_half_spaces(design: &GemDesign) -> Vec<FacetPlane> {
    let mut planes = Vec::new();
    for (tier_index, tier) in design.tiers.iter().enumerate() {
        let expanded = expand_symmetry_indices(&tier.indices, design.symmetry, design.gear);
        // Table (0.0) or culet (-0.0) planes are rotationally invariant; keep a single plane.
        let is_polar = tier.angle_deg.abs() < 1.0e-9;
        let iter_indices = if is_polar && !expanded.is_empty() {
            &expanded[..1]
        } else {
            &expanded[..]
        };
        for &idx in iter_indices {
            let normal = facet_normal(tier.angle_deg, idx, design.gear, design.offset);
            let dup = planes.iter().any(|p: &FacetPlane| {
                p.normal.dot(normal) > 1.0 - 1.0e-9 && (p.distance - tier.distance).abs() < 1.0e-7
            });
            if !dup {
                planes.push(FacetPlane {
                    normal,
                    distance: tier.distance,
                    tier_index,
                    facet_index: idx,
                    angle_deg: tier.angle_deg,
                    name: tier.name.clone(),
                });
            }
        }
    }
    planes
}

/// A single convex polygonal facet belonging to a [`GemMesh`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GemFace {
    /// Counter-clockwise ordered boundary vertices when viewed from outside.
    pub vertices: Vec<Vec3>,
    /// Outward unit plane normal.
    pub normal: Vec3,
    /// Source cutting tier index (`usize::MAX` for carved concave faces).
    pub tier_index: usize,
    /// Source tier elevation angle in degrees.
    pub angle_deg: f64,
    /// Optional label from the cutting tier or mandrel.
    pub name: Option<String>,
}

/// Quantitative geometric and gemological metrics derived from a [`GemMesh`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GemMetrics {
    pub length_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    /// Horizontal aspect ratio `max(L, W) / min(L, W)`.
    pub lw_ratio: f64,
    /// Total depth ratio `H / min(L, W)`.
    pub hw_ratio: f64,
    /// Table width ratio `T / min(L, W)`.
    pub tw_ratio: f64,
    /// Signed tetrahedral volume in cubic millimeters.
    pub volume_mm3: f64,
    /// True when every undirected welded edge has exactly two oppositely oriented half-edges.
    pub is_watertight: bool,
    /// True when all vertices lie strictly inside the initial clipping sentinel cube.
    pub is_bounded: bool,
    pub face_count: usize,
    pub vertex_count: usize,
}

impl GemMetrics {
    /// Converts volume in cubic millimeters to carats (`1 ct = 200 mg`).
    #[must_use]
    pub fn carat_weight(&self, specific_gravity: f64) -> f64 {
        (self.volume_mm3.max(0.0) * specific_gravity.max(0.0)) / 200.0
    }
}

/// Complete faceted polyhedron with sharp-normal triangulated buffers and analytic planes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GemMesh {
    pub planes: Vec<FacetPlane>,
    pub faces: Vec<GemFace>,
    /// Sharp-normal vertex positions (one set per polygon corner).
    pub sharp_vertices: Vec<Vec3>,
    /// Sharp-normal outward vectors matching `sharp_vertices`.
    pub sharp_normals: Vec<Vec3>,
    /// Triangle index buffer referencing `sharp_vertices`.
    pub indices: Vec<u32>,
    pub metrics: GemMetrics,
}

fn basis_for_normal(normal: Vec3) -> (Vec3, Vec3) {
    let ref_axis = if normal.y.abs() < 0.9 {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let u = ref_axis.cross(normal).normalized();
    let v = normal.cross(u).normalized();
    (u, v)
}

fn dedup_points(points: &[Vec3]) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::with_capacity(points.len());
    for &p in points {
        if !out
            .iter()
            .any(|q| (p - *q).len_sq() <= VERTEX_DEDUP_EPS * VERTEX_DEDUP_EPS)
        {
            out.push(p);
        }
    }
    out
}

fn order_ccw(points: &[Vec3], normal: Vec3) -> Vec<Vec3> {
    let unique = dedup_points(points);
    if unique.len() < 3 {
        return Vec::new();
    }
    let mut centroid = Vec3::default();
    for &p in &unique {
        centroid = centroid + p;
    }
    centroid = centroid.scale(1.0 / unique.len() as f64);
    let (u, v) = basis_for_normal(normal);
    let mut keyed: Vec<(f64, Vec3)> = unique
        .into_iter()
        .map(|p| {
            let rel = p - centroid;
            let angle = rel.dot(v).atan2(rel.dot(u));
            (angle, p)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
    keyed.into_iter().map(|(_, p)| p).collect()
}

fn polygon_area(verts: &[Vec3]) -> f64 {
    if verts.len() < 3 {
        return 0.0;
    }
    let v0 = verts[0];
    let mut sum = Vec3::default();
    for i in 1..(verts.len() - 1) {
        sum = sum + (verts[i] - v0).cross(verts[i + 1] - v0);
    }
    0.5 * sum.len()
}

fn clip_polygon_against_plane(
    verts: &[Vec3],
    normal: Vec3,
    distance: f64,
) -> (Vec<Vec3>, Vec<Vec3>) {
    let mut out = Vec::with_capacity(verts.len() + 1);
    let mut cap_pts = Vec::new();
    if verts.is_empty() {
        return (out, cap_pts);
    }

    let n = verts.len();
    for i in 0..n {
        let a = verts[i];
        let b = verts[(i + 1) % n];
        let da = normal.dot(a) - distance;
        let db = normal.dot(b) - distance;
        let a_in = da <= PLANE_EPS;
        let b_in = db <= PLANE_EPS;

        if da.abs() <= PLANE_EPS {
            cap_pts.push(a);
        }

        if a_in && b_in {
            out.push(b);
        } else if a_in && !b_in {
            let denom = da - db;
            if denom.abs() > 1.0e-15 {
                let t = (da / denom).clamp(0.0, 1.0);
                let hit = a.lerp(b, t);
                out.push(hit);
                cap_pts.push(hit);
            }
        } else if !a_in && b_in {
            let denom = da - db;
            if denom.abs() > 1.0e-15 {
                let t = (da / denom).clamp(0.0, 1.0);
                let hit = a.lerp(b, t);
                out.push(hit);
                cap_pts.push(hit);
            }
            out.push(b);
        }
    }

    let cleaned = dedup_points(&out);
    (cleaned, cap_pts)
}

fn initial_sentinel_box(extent: f64) -> Vec<GemFace> {
    let e = extent;
    let p000 = Vec3::new(-e, -e, -e);
    let p100 = Vec3::new(e, -e, -e);
    let p110 = Vec3::new(e, e, -e);
    let p010 = Vec3::new(-e, e, -e);
    let p001 = Vec3::new(-e, -e, e);
    let p101 = Vec3::new(e, -e, e);
    let p111 = Vec3::new(e, e, e);
    let p011 = Vec3::new(-e, e, e);

    vec![
        GemFace {
            vertices: vec![p101, p100, p110, p111],
            normal: Vec3::new(1.0, 0.0, 0.0),
            tier_index: usize::MAX,
            angle_deg: 90.0,
            name: None,
        },
        GemFace {
            vertices: vec![p000, p001, p011, p010],
            normal: Vec3::new(-1.0, 0.0, 0.0),
            tier_index: usize::MAX,
            angle_deg: 90.0,
            name: None,
        },
        GemFace {
            vertices: vec![p011, p111, p110, p010],
            normal: Vec3::new(0.0, 1.0, 0.0),
            tier_index: usize::MAX,
            angle_deg: 0.0,
            name: None,
        },
        GemFace {
            vertices: vec![p000, p100, p101, p001],
            normal: Vec3::new(0.0, -1.0, 0.0),
            tier_index: usize::MAX,
            angle_deg: -0.0,
            name: None,
        },
        GemFace {
            vertices: vec![p001, p101, p111, p011],
            normal: Vec3::new(0.0, 0.0, 1.0),
            tier_index: usize::MAX,
            angle_deg: 90.0,
            name: None,
        },
        GemFace {
            vertices: vec![p100, p000, p010, p110],
            normal: Vec3::new(0.0, 0.0, -1.0),
            tier_index: usize::MAX,
            angle_deg: 90.0,
            name: None,
        },
    ]
}

type VertexKey = (i64, i64, i64);
type EdgeKey = (VertexKey, VertexKey);

fn quantized_vertex(v: Vec3) -> VertexKey {
    (
        (v.x * WELD_SCALE).round() as i64,
        (v.y * WELD_SCALE).round() as i64,
        (v.z * WELD_SCALE).round() as i64,
    )
}

/// Computes sharp-normal GPU buffers and geometric/watertight metrics for `faces`.
#[must_use]
pub fn finalize_mesh(
    planes: Vec<FacetPlane>,
    faces: Vec<GemFace>,
    sentinel_extent: f64,
) -> GemMesh {
    let mut sharp_vertices = Vec::new();
    let mut sharp_normals = Vec::new();
    let mut indices = Vec::new();

    let mut min_p = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max_p = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut volume_acc = 0.0;
    let mut is_bounded = true;
    let mut table_width = 0.0;

    let mut edge_counts: BTreeMap<EdgeKey, i32> = BTreeMap::new();

    for face in &faces {
        if face.vertices.len() < 3 {
            continue;
        }
        let base = sharp_vertices.len() as u32;
        for &v in &face.vertices {
            sharp_vertices.push(v);
            sharp_normals.push(face.normal);
            min_p.x = min_p.x.min(v.x);
            min_p.y = min_p.y.min(v.y);
            min_p.z = min_p.z.min(v.z);
            max_p.x = max_p.x.max(v.x);
            max_p.y = max_p.y.max(v.y);
            max_p.z = max_p.z.max(v.z);
            if v.x.abs() > sentinel_extent * 0.99
                || v.y.abs() > sentinel_extent * 0.99
                || v.z.abs() > sentinel_extent * 0.99
            {
                is_bounded = false;
            }
        }
        let v0 = face.vertices[0];
        for i in 1..(face.vertices.len() - 1) {
            let v1 = face.vertices[i];
            let v2 = face.vertices[i + 1];
            indices.push(base);
            indices.push(base + i as u32);
            indices.push(base + i as u32 + 1);
            volume_acc += v0.dot(v1.cross(v2));
        }
        // Directed half-edge tracking for watertight check.
        let n = face.vertices.len();
        for i in 0..n {
            let a = quantized_vertex(face.vertices[i]);
            let b = quantized_vertex(face.vertices[(i + 1) % n]);
            if a == b {
                continue;
            }
            if a < b {
                *edge_counts.entry((a, b)).or_insert(0) += 1;
            } else {
                *edge_counts.entry((b, a)).or_insert(0) -= 1;
            }
        }
        if face.normal.y > 0.99 && face.angle_deg.abs() < 1.0e-3 {
            let mut t_min_x = f64::INFINITY;
            let mut t_max_x = f64::NEG_INFINITY;
            let mut t_min_z = f64::INFINITY;
            let mut t_max_z = f64::NEG_INFINITY;
            for &v in &face.vertices {
                t_min_x = t_min_x.min(v.x);
                t_max_x = t_max_x.max(v.x);
                t_min_z = t_min_z.min(v.z);
                t_max_z = t_max_z.max(v.z);
            }
            table_width = (t_max_x - t_min_x).min(t_max_z - t_min_z).max(table_width);
        }
    }

    let length_mm = if max_p.x > min_p.x {
        max_p.x - min_p.x
    } else {
        0.0
    };
    let width_mm = if max_p.z > min_p.z {
        max_p.z - min_p.z
    } else {
        0.0
    };
    let height_mm = if max_p.y > min_p.y {
        max_p.y - min_p.y
    } else {
        0.0
    };
    let min_lw = length_mm.min(width_mm);
    let max_lw = length_mm.max(width_mm);
    let lw_ratio = if min_lw > 1.0e-9 {
        max_lw / min_lw
    } else {
        1.0
    };
    let hw_ratio = if min_lw > 1.0e-9 {
        height_mm / min_lw
    } else {
        0.0
    };
    let tw_ratio = if min_lw > 1.0e-9 {
        table_width / min_lw
    } else {
        0.0
    };
    let is_watertight = !edge_counts.is_empty() && edge_counts.values().all(|&bal| bal == 0);

    let metrics = GemMetrics {
        length_mm,
        width_mm,
        height_mm,
        lw_ratio,
        hw_ratio,
        tw_ratio,
        volume_mm3: (volume_acc / 6.0).abs(),
        is_watertight,
        is_bounded,
        face_count: faces.len(),
        vertex_count: sharp_vertices.len(),
    };

    GemMesh {
        planes,
        faces,
        sharp_vertices,
        sharp_normals,
        indices,
        metrics,
    }
}

/// Builds a convex faceted [`GemMesh`] by 3D Sutherland-Hodgman half-space clipping.
pub fn build_gem_mesh(design: &GemDesign) -> Result<GemMesh, GemGeometryError> {
    if design.gear == 0 || design.gear > 1024 {
        return Err(GemGeometryError::InvalidGear(design.gear));
    }
    if design.symmetry.fold == 0 || design.symmetry.fold > 128 {
        return Err(GemGeometryError::InvalidSymmetryFold(design.symmetry.fold));
    }
    if design.tiers.is_empty() {
        return Err(GemGeometryError::EmptyDesign);
    }

    let planes = build_half_spaces(design);
    if planes.is_empty() {
        return Err(GemGeometryError::EmptyDesign);
    }

    let max_dist = planes
        .iter()
        .map(|p| p.distance.abs())
        .fold(1.0_f64, f64::max);
    let sentinel_extent = max_dist * 4.0 + 10.0;
    let mut faces = initial_sentinel_box(sentinel_extent);

    for plane in &planes {
        let mut next_faces = Vec::with_capacity(faces.len() + 1);
        let mut cap_points = Vec::new();
        for face in faces {
            let (clipped, hits) =
                clip_polygon_against_plane(&face.vertices, plane.normal, plane.distance);
            cap_points.extend(hits);
            if clipped.len() >= 3 && polygon_area(&clipped) > 1.0e-9 {
                next_faces.push(GemFace {
                    vertices: clipped,
                    normal: face.normal,
                    tier_index: face.tier_index,
                    angle_deg: face.angle_deg,
                    name: face.name,
                });
            }
        }

        let ordered_cap = order_ccw(&cap_points, plane.normal);
        if ordered_cap.len() >= 3 && polygon_area(&ordered_cap) > 1.0e-9 {
            next_faces.push(GemFace {
                vertices: ordered_cap,
                normal: plane.normal,
                tier_index: plane.tier_index,
                angle_deg: plane.angle_deg,
                name: plane.name.clone(),
            });
        }
        faces = next_faces;
    }

    if faces.is_empty() {
        return Err(GemGeometryError::EmptyPolyhedron);
    }

    Ok(finalize_mesh(planes, faces, sentinel_extent))
}
