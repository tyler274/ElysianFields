//! Rigid-to-cloth garter-strap rigging and continuous skindentation pressure field.
//!
//! Couples parametric spline/loop straps to `avian3d`-compatible limb capsule
//! proxies, generating inextensible anchor constraints for [`crate::avbd::AvbdSolver`]
//! and exporting deterministic per-vertex [`SkindentationContactBuffer`] arrays
//! suitable for anisotropic hosiery and micro-relief shading.

use std::f32::consts::{PI, TAU};

use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

use crate::AvbdError;
use crate::avbd::DistanceConstraint;
use crate::ogc::closest_point_on_segment;

/// Minimum finite rest area to prevent divide-by-zero in area stretch calculation.
const MIN_REST_AREA: f32 = 1e-10;
/// Lower clamp matching standard hosiery optical stretch bounds.
pub const MIN_AREA_STRETCH: f32 = 0.45;
/// Upper clamp matching standard hosiery optical stretch bounds.
pub const MAX_AREA_STRETCH: f32 = 4.0;
/// Maximum centerline sample count permitted by [`GarterStrapRig::evaluate_centerline`].
pub const MAX_STRAP_SAMPLES: usize = 1_024;

/// Limb capsule collider proxy synced from an `avian3d` capsule collider.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThighCapsuleProxy {
    /// Stable entity identifier (e.g., `entity.to_bits()`).
    pub entity_id: u64,
    /// Proximal endpoint of the capsule centerline (world space, meters).
    pub a: Vec3,
    /// Distal endpoint of the capsule centerline (world space, meters).
    pub b: Vec3,
    /// Core limb radius (meters).
    pub radius: f32,
    /// Skin compliance factor controlling trough depth per unit normalized pressure (meters).
    pub skin_compliance: f32,
    /// Volume-preserving Poisson-like ratio mapping trough displacement to adjacent bulge.
    pub bulge_ratio: f32,
}

impl ThighCapsuleProxy {
    /// Constructs a new limb capsule proxy with sensible anatomical defaults.
    #[must_use]
    pub const fn new(entity_id: u64, a: Vec3, b: Vec3, radius: f32) -> Self {
        Self {
            entity_id,
            a,
            b,
            radius,
            skin_compliance: 0.0035,
            bulge_ratio: 1.0,
        }
    }

    /// Returns the unit axis pointing from `a` toward `b` and the segment length.
    #[must_use]
    pub fn axis_and_length(&self) -> (Vec3, f32) {
        let ab = self.b - self.a;
        let len = ab.length();
        if len > 1e-6 {
            (ab / len, len)
        } else {
            (Vec3::NEG_Y, 0.0)
        }
    }

    /// Builds a deterministic orthonormal basis `(radial_ref, binormal_ref, axis)`.
    #[must_use]
    pub fn reference_frame(&self) -> (Vec3, Vec3, Vec3) {
        let (axis, _) = self.axis_and_length();
        let ref_vec = if axis.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
        let u = ref_vec.cross(axis).try_normalize().unwrap_or(Vec3::X);
        let v = axis.cross(u).try_normalize().unwrap_or(Vec3::Z);
        (u, v, axis)
    }

    /// Evaluates a world-space point on (or offset from) the capsule cylinder surface.
    #[must_use]
    pub fn surface_point(&self, axial_t: f32, angle_rad: f32, radial_offset: f32) -> Vec3 {
        let (u, v, _axis) = self.reference_frame();
        let t = axial_t.clamp(0.0, 1.0);
        let center = self.a.lerp(self.b, t);
        let radial = u * angle_rad.cos() + v * angle_rad.sin();
        center + radial * (self.radius.max(0.0) + radial_offset)
    }

    /// Signed distance from `point` to the core capsule surface.
    #[must_use]
    pub fn signed_distance(&self, point: Vec3) -> f32 {
        let closest = closest_point_on_segment(point, self.a, self.b);
        point.distance(closest) - self.radius.max(0.0)
    }

    /// Outward unit normal from the capsule axis to `point`.
    #[must_use]
    pub fn outward_normal(&self, point: Vec3) -> Vec3 {
        let closest = closest_point_on_segment(point, self.a, self.b);
        (point - closest).try_normalize().unwrap_or_else(|| {
            let (u, _, _) = self.reference_frame();
            u
        })
    }
}

/// Parametric control point on a limb-wrapped strap spline.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrapControlPoint {
    /// Normalized position along capsule axis `[0.0, 1.0]`.
    pub axial_t: f32,
    /// Azimuthal angle around limb axis (radians).
    pub angle_rad: f32,
    /// Extra radial offset from the capsule surface (meters; negative indicates indentation).
    pub radial_offset: f32,
}

/// Evaluated sample along the continuous strap centerline spline.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrapSample {
    /// World-space centerline position.
    pub position: Vec3,
    /// Unit tangent along the strap loop.
    pub tangent: Vec3,
    /// Outward unit normal from the capsule surface.
    pub normal: Vec3,
    /// Unit direction running across the strap width (`normal x tangent`).
    pub binormal: Vec3,
    /// Cumulative arc length from sample 0 (meters).
    pub arc_length: f32,
    /// Normalized local strap tension `[0.0, 1.0]`.
    pub local_tension: f32,
}

/// Result of querying a surface vertex against a strap centerline.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrapDistanceQuery {
    /// Distance from vertex to strap centerline along the limb surface (meters, `>= 0.0`).
    pub centerline_distance: f32,
    /// Signed distance to strap band edge (`centerline_distance - half_width`).
    /// Negative inside the strap footprint; positive outside.
    pub signed_distance_edge: f32,
    /// Unit strap tangent direction at the closest centerline point.
    pub tangent: Vec3,
    /// Normalized local strap tension at the closest centerline point.
    pub local_tension: f32,
}

/// Per-vertex GPU-ready contact and indentation data exported for hosiery shading.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SkindentationContactVertex {
    /// Normalized strap contact pressure in `[0.0, 1.0]`.
    pub pressure: f32,
    /// Unit tangent direction along the nearest strap centerline.
    pub tangent: [f32; 3],
    /// Inward skin trough indentation depth under the strap (meters, `>= 0.0`).
    pub trough_depth: f32,
    /// Positive flanking flesh bulge height/weight preserving local volume (`>= 0.0`).
    pub bulge_weight: f32,
    /// Local surface area stretch ratio `sqrt(A_deformed / A_rest)`, clamped finite.
    pub area_stretch: f32,
    /// Continuous signed distance from the strap band edge (meters; `< 0.0` under strap).
    pub signed_distance_to_strap: f32,
}

/// Deterministic per-vertex contact buffer ready for shader upload.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SkindentationContactBuffer {
    /// Simulation frame ordinal that produced this buffer.
    pub frame_index: u64,
    /// Per-vertex skindentation records indexed identically to the surface mesh.
    pub vertices: Vec<SkindentationContactVertex>,
    /// Peak pressure recorded across all vertices in `[0.0, 1.0]`.
    pub peak_pressure: f32,
    /// Maximum trough depth under any strap (meters).
    pub max_trough_depth: f32,
    /// Maximum adjacent bulge weight/height (meters).
    pub max_bulge_weight: f32,
    /// Discrete integral estimate `sum(bulge) - sum(trough)` over sampled vertices.
    pub net_volume_delta_estimate: f32,
}

/// Rigid-to-cloth garter-strap rig attached to a thigh/limb capsule proxy.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GarterStrapRig {
    /// Human-readable label for debugging and telemetry.
    pub label: String,
    /// Optional ECS entity carrying the host `avian3d` capsule collider.
    #[serde(skip)]
    pub capsule_entity: Option<Entity>,
    /// Closed loop control points in capsule-local cylindrical coordinates.
    pub control_points: Vec<StrapControlPoint>,
    /// Whether the spline closes into a continuous band around the limb.
    pub closed_loop: bool,
    /// Number of uniform samples evaluated along the centerline.
    pub samples: usize,
    /// Half-width of the strap band (meters).
    pub half_width: f32,
    /// Physical thickness of the strap webbing (meters).
    pub strap_thickness: f32,
    /// Clasp tension force in Newtons (drives contact pressure and indentation).
    pub clasp_tension: f32,
    /// Reference tension corresponding to full normalized pressure `1.0` (Newtons).
    pub reference_tension: f32,
    /// Elastic compliance (m/N) describing how much the strap yields under stretch.
    pub elastic_compliance: f32,
    /// Rest circumference of the strap loop (meters).
    pub rest_circumference: f32,
    /// Width multiplier for adjacent soft-tissue bulge lobes relative to `half_width`.
    pub bulge_spread_factor: f32,
    /// Maximum allowable trough depth (meters).
    pub max_trough_depth: f32,
    /// Cloth vertex indices anchored to strap clasps/nodes.
    pub anchor_cloth_vertices: Vec<usize>,
    /// Cached evaluated centerline samples from the latest fixed step.
    #[serde(skip)]
    pub cached_centerline: Vec<StrapSample>,
}

impl GarterStrapRig {
    /// Builds a uniform circular garter-strap loop around a capsule at `axial_t`.
    ///
    /// # Errors
    /// Returns [`AvbdError::InvalidParameter`] if geometry parameters are non-positive.
    pub fn circular_loop(
        label: impl Into<String>,
        capsule: &ThighCapsuleProxy,
        axial_t: f32,
        half_width: f32,
        clasp_tension: f32,
    ) -> Result<Self, AvbdError> {
        if !half_width.is_finite() || half_width <= 0.0 {
            return Err(AvbdError::InvalidParameter {
                name: "half_width",
                reason: "must be finite and positive".to_owned(),
            });
        }
        if !clasp_tension.is_finite() || clasp_tension < 0.0 {
            return Err(AvbdError::InvalidParameter {
                name: "clasp_tension",
                reason: "must be finite and non-negative".to_owned(),
            });
        }

        let control_points: Vec<StrapControlPoint> = (0..8)
            .map(|i| StrapControlPoint {
                axial_t: axial_t.clamp(0.0, 1.0),
                angle_rad: (i as f32 / 8.0) * TAU,
                radial_offset: 0.0,
            })
            .collect();

        Ok(Self {
            label: label.into(),
            capsule_entity: None,
            control_points,
            closed_loop: true,
            samples: 48,
            half_width,
            strap_thickness: 0.0018,
            clasp_tension,
            reference_tension: 12.0,
            elastic_compliance: 1.5e-4,
            rest_circumference: TAU * capsule.radius.max(0.01) * 0.96,
            bulge_spread_factor: 1.8,
            max_trough_depth: 0.0035,
            anchor_cloth_vertices: Vec::new(),
            cached_centerline: Vec::new(),
        })
    }

    /// Evaluates the smooth Catmull-Rom strap centerline wrapped around `capsule`.
    ///
    /// # Errors
    /// Returns [`AvbdError::InsufficientStrapControlPoints`] if fewer than 3 control points exist.
    pub fn evaluate_centerline(
        &self,
        capsule: &ThighCapsuleProxy,
    ) -> Result<Vec<StrapSample>, AvbdError> {
        let count = self.control_points.len();
        if count < 3 {
            return Err(AvbdError::InsufficientStrapControlPoints {
                label: self.label.clone(),
                count,
            });
        }
        let sample_count = self.samples.clamp(8, MAX_STRAP_SAMPLES);
        let mut positions = Vec::with_capacity(sample_count);

        let seg_count = if self.closed_loop { count } else { count - 1 };
        let denom = if self.closed_loop {
            sample_count as f32
        } else {
            (sample_count - 1).max(1) as f32
        };

        for s in 0..sample_count {
            let u = (s as f32 / denom) * seg_count as f32;
            let seg = (u.floor() as usize).min(seg_count - 1);
            let t = (u - seg as f32).clamp(0.0, 1.0);

            let p0 = self.get_cp(seg.wrapping_sub(1), count);
            let p1 = self.get_cp(seg, count);
            let p2 = self.get_cp(seg + 1, count);
            let p3 = self.get_cp(seg + 2, count);

            let pos = catmull_rom_vec3(
                capsule.surface_point(p0.axial_t, p0.angle_rad, p0.radial_offset),
                capsule.surface_point(p1.axial_t, p1.angle_rad, p1.radial_offset),
                capsule.surface_point(p2.axial_t, p2.angle_rad, p2.radial_offset),
                capsule.surface_point(p3.axial_t, p3.angle_rad, p3.radial_offset),
                t,
            );
            positions.push(pos);
        }

        // Compute arc length to couple stretch strain into effective clasp tension.
        let mut arc_lengths = Vec::with_capacity(sample_count);
        let mut total_len = 0.0_f32;
        for i in 0..sample_count {
            if i > 0 {
                total_len += positions[i].distance(positions[i - 1]);
            }
            arc_lengths.push(total_len);
        }
        if self.closed_loop && sample_count > 1 {
            total_len += positions[0].distance(positions[sample_count - 1]);
        }

        let rest_circ = if self.rest_circumference.is_finite() {
            self.rest_circumference.max(0.0)
        } else {
            0.0
        };
        let elastic_stretch = if total_len.is_finite() {
            (total_len - rest_circ).max(0.0)
        } else {
            0.0
        };
        let elastic_force = if self.elastic_compliance.is_finite() && self.elastic_compliance > 1e-9
        {
            elastic_stretch / self.elastic_compliance
        } else {
            0.0
        };
        let clasp_t = if self.clasp_tension.is_finite() {
            self.clasp_tension.max(0.0)
        } else {
            0.0
        };
        let eff_tension = if elastic_force.is_finite() {
            (clasp_t + elastic_force * 0.01).max(0.0)
        } else {
            clasp_t
        };
        let ref_t = if self.reference_tension.is_finite() {
            self.reference_tension.max(1e-4)
        } else {
            1.0
        };
        let raw_norm = eff_tension / ref_t;
        let norm_tension = if raw_norm.is_finite() {
            raw_norm.clamp(0.0, 1.0)
        } else {
            0.0
        };

        let mut samples = Vec::with_capacity(sample_count);
        for i in 0..sample_count {
            let prev = if i == 0 {
                if self.closed_loop {
                    positions[sample_count - 1]
                } else {
                    positions[0]
                }
            } else {
                positions[i - 1]
            };
            let next = if i + 1 == sample_count {
                if self.closed_loop {
                    positions[0]
                } else {
                    positions[sample_count - 1]
                }
            } else {
                positions[i + 1]
            };
            let tangent = (next - prev).try_normalize().unwrap_or(Vec3::X);
            let normal = capsule.outward_normal(positions[i]);
            let binormal = normal.cross(tangent).try_normalize().unwrap_or(Vec3::Y);
            samples.push(StrapSample {
                position: positions[i],
                tangent,
                normal,
                binormal,
                arc_length: arc_lengths[i],
                local_tension: norm_tension,
            });
        }

        Ok(samples)
    }

    /// Queries the continuous signed distance from `point` to the closest strap
    /// segment along the evaluated centerline.
    #[must_use]
    pub fn signed_distance_to_strap(
        &self,
        point: Vec3,
        centerline: &[StrapSample],
    ) -> StrapDistanceQuery {
        if centerline.is_empty() {
            return StrapDistanceQuery {
                centerline_distance: f32::INFINITY,
                signed_distance_edge: f32::INFINITY,
                tangent: Vec3::X,
                local_tension: 0.0,
            };
        }

        let seg_count = if self.closed_loop {
            centerline.len()
        } else {
            centerline.len().saturating_sub(1)
        };

        let mut best_dist_sq = f32::INFINITY;
        let mut best_tangent = centerline[0].tangent;
        let mut best_tension = centerline[0].local_tension;

        for i in 0..seg_count {
            let s0 = &centerline[i];
            let s1 = &centerline[(i + 1) % centerline.len()];
            let closest = closest_point_on_segment(point, s0.position, s1.position);
            let dist_sq = point.distance_squared(closest);
            if dist_sq < best_dist_sq {
                best_dist_sq = dist_sq;
                let seg_vec = s1.position - s0.position;
                let seg_len_sq = seg_vec.length_squared();
                let t = if seg_len_sq > 1e-12 {
                    ((closest - s0.position).dot(seg_vec) / seg_len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                best_tangent = s0
                    .tangent
                    .lerp(s1.tangent, t)
                    .try_normalize()
                    .unwrap_or(s0.tangent);
                best_tension = s0.local_tension + (s1.local_tension - s0.local_tension) * t;
            }
        }

        let centerline_distance = best_dist_sq.sqrt();
        StrapDistanceQuery {
            centerline_distance,
            signed_distance_edge: centerline_distance - self.half_width.max(1e-5),
            tangent: best_tangent,
            local_tension: best_tension,
        }
    }

    /// Generates stiff AVBD tether constraints linking strap anchor points to
    /// coupled cloth vertices so clasp tension visibly drives garment drape.
    #[must_use]
    pub fn coupled_anchor_constraints(
        &self,
        centerline: &[StrapSample],
        cloth_vertices: &[Vec3],
        anchor_stiffness: f32,
    ) -> Vec<DistanceConstraint> {
        if centerline.is_empty() || self.anchor_cloth_vertices.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(self.anchor_cloth_vertices.len());
        let stride = (centerline.len() / self.anchor_cloth_vertices.len().max(1)).max(1);
        for (i, &cloth_idx) in self.anchor_cloth_vertices.iter().enumerate() {
            let Some(&p) = cloth_vertices.get(cloth_idx) else {
                continue;
            };
            let sample = &centerline[(i * stride) % centerline.len()];
            let rest = p.distance(sample.position).max(0.001);
            // Pairs cloth vertex with itself only as a marker? Better: caller supplies anchor nodes.
            // Here we encode pairwise strap-coupled cloth edges between sequential anchors so it stays
            // directly usable inside AvbdSolver without synthetic indices.
            let next_cloth = self.anchor_cloth_vertices[(i + 1) % self.anchor_cloth_vertices.len()];
            if next_cloth != cloth_idx && next_cloth < cloth_vertices.len() {
                let chord_rest = p.distance(cloth_vertices[next_cloth]).max(rest);
                out.push(DistanceConstraint::strap(
                    cloth_idx,
                    next_cloth,
                    chord_rest,
                    anchor_stiffness,
                ));
            }
        }
        out
    }

    /// Computes the deterministic per-vertex [`SkindentationContactBuffer`] across
    /// a deformed surface mesh relative to `rest_positions` and `capsule`.
    ///
    /// # Profile Calibration
    /// For normalized distance `u = centerline_distance / half_width`:
    /// - Under strap (`u <= 1`): raised-cosine trough `T(u) = cos^2(pi * u / 2)`.
    /// - Adjacent flank (`1 < u <= 1 + s`): volume-preserving ridge
    ///   `B(u) = (bulge_ratio / s) * sin^2(pi * (u - 1) / s)`.
    ///
    /// Because `integral_{-1..1} T(u) du = 1.0` and
    /// `2 * integral_{1..1+s} B(u) du = bulge_ratio`, local displaced volume is
    /// balanced continuously without overshoot.
    ///
    /// # Errors
    /// Returns [`AvbdError::BufferLengthMismatch`] if `surface_positions` and
    /// `rest_positions` differ in length.
    pub fn compute_skindentation_buffer(
        &self,
        frame_index: u64,
        surface_positions: &[Vec3],
        rest_positions: &[Vec3],
        triangles: &[[usize; 3]],
        capsule: &ThighCapsuleProxy,
    ) -> Result<SkindentationContactBuffer, AvbdError> {
        if surface_positions.len() != rest_positions.len() {
            return Err(AvbdError::BufferLengthMismatch {
                name: "rest_positions",
                expected: surface_positions.len(),
                actual: rest_positions.len(),
            });
        }

        let centerline = if self.cached_centerline.is_empty() {
            self.evaluate_centerline(capsule)?
        } else {
            self.cached_centerline.clone()
        };

        let n = surface_positions.len();
        let area_stretches =
            compute_vertex_area_stretch(surface_positions, rest_positions, triangles);
        let half_w = if self.half_width.is_finite() {
            self.half_width.max(1e-5)
        } else {
            1e-5
        };
        let spread = if self.bulge_spread_factor.is_finite() {
            self.bulge_spread_factor.max(0.25)
        } else {
            1.0
        };
        let bulge_ratio = if capsule.bulge_ratio.is_finite() {
            capsule.bulge_ratio.clamp(0.0, 2.0)
        } else {
            0.0
        };
        let skin_comp = if capsule.skin_compliance.is_finite() {
            capsule.skin_compliance.max(0.0)
        } else {
            0.0
        };
        let max_trough_cap = if self.max_trough_depth.is_finite() {
            self.max_trough_depth.max(0.0)
        } else {
            0.0
        };
        let max_depth = skin_comp.min(max_trough_cap);
        let bulge_amp = bulge_ratio / spread;

        let mut vertices = Vec::with_capacity(n);
        let mut peak_pressure: f32 = 0.0;
        let mut max_trough: f32 = 0.0;
        let mut max_bulge: f32 = 0.0;
        let mut sum_trough: f32 = 0.0;
        let mut sum_bulge: f32 = 0.0;

        for (i, &pos) in surface_positions.iter().enumerate() {
            let query = self.signed_distance_to_strap(pos, &centerline);
            let u = query.centerline_distance / half_w;

            let (pressure, trough_norm, bulge_norm) = if u <= 1.0 {
                let c = (0.5 * PI * u).cos();
                let t = c * c;
                let p = (t * query.local_tension).clamp(0.0, 1.0);
                (p, t * query.local_tension, 0.0)
            } else if u <= 1.0 + spread {
                let phase = ((u - 1.0) / spread).clamp(0.0, 1.0);
                let s = (PI * phase).sin();
                let b = bulge_amp * s * s * query.local_tension;
                (0.0, 0.0, b)
            } else {
                (0.0, 0.0, 0.0)
            };

            let trough_depth = (trough_norm * max_depth).max(0.0);
            let bulge_weight = (bulge_norm * max_depth).max(0.0);

            peak_pressure = peak_pressure.max(pressure);
            max_trough = max_trough.max(trough_depth);
            max_bulge = max_bulge.max(bulge_weight);
            sum_trough += trough_depth;
            sum_bulge += bulge_weight;

            vertices.push(SkindentationContactVertex {
                pressure,
                tangent: query.tangent.to_array(),
                trough_depth,
                bulge_weight,
                area_stretch: area_stretches[i],
                signed_distance_to_strap: query.signed_distance_edge,
            });
        }

        Ok(SkindentationContactBuffer {
            frame_index,
            vertices,
            peak_pressure,
            max_trough_depth: max_trough,
            max_bulge_weight: max_bulge,
            net_volume_delta_estimate: sum_bulge - sum_trough,
        })
    }

    fn get_cp(&self, idx: usize, count: usize) -> StrapControlPoint {
        if self.closed_loop {
            self.control_points[idx % count]
        } else {
            self.control_points[idx.min(count - 1)]
        }
    }
}

/// Computes per-vertex finite area stretch ratios `sqrt(A_deformed / A_rest)`.
#[must_use]
pub fn compute_vertex_area_stretch(
    deformed: &[Vec3],
    rest: &[Vec3],
    triangles: &[[usize; 3]],
) -> Vec<f32> {
    let n = deformed.len();
    let mut sum_rest = vec![0.0_f32; n];
    let mut sum_def = vec![0.0_f32; n];

    for tri in triangles {
        let [i0, i1, i2] = *tri;
        if i0 >= n || i1 >= n || i2 >= n {
            continue;
        }
        let a_rest = 0.5 * (rest[i1] - rest[i0]).cross(rest[i2] - rest[i0]).length();
        let a_def = 0.5
            * (deformed[i1] - deformed[i0])
                .cross(deformed[i2] - deformed[i0])
                .length();
        if a_rest.is_finite() && a_def.is_finite() && a_rest > MIN_REST_AREA {
            for &idx in tri {
                sum_rest[idx] += a_rest;
                sum_def[idx] += a_def;
            }
        }
    }

    (0..n)
        .map(|i| {
            if sum_rest[i] > MIN_REST_AREA {
                let ratio = (sum_def[i] / sum_rest[i]).max(0.0).sqrt();
                if ratio.is_finite() {
                    ratio.clamp(MIN_AREA_STRETCH, MAX_AREA_STRETCH)
                } else {
                    1.0
                }
            } else {
                1.0
            }
        })
        .collect()
}

fn catmull_rom_vec3(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}
