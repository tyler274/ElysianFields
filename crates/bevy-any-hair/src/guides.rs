//! Macro C2-continuous natural cubic spline / Catmull-Rom master guide
//! generator, deterministic child strand clumping/curl/flyaway synthesis, and
//! XPBD/AVBD simulation binding attribute emission.

use std::f32::consts::TAU;
use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::flow_field::HairFlowField;
use crate::math::{Aabb3, Rng64, Vec3, Vec3Ext, clamp01, smoothstep};
use crate::scalp::{HairlineMask, ScalpProxy, sample_scalp_roots};

/// Default target count of macro master guide strands.
pub const DEFAULT_MASTER_GUIDE_COUNT: usize = 592;
/// Minimum allowed target master guide count.
pub const MIN_MASTER_GUIDE_COUNT: usize = 580;
/// Maximum allowed target master guide count.
pub const MAX_MASTER_GUIDE_COUNT: usize = 605;
/// Maximum allowed resampled vertices per master guide.
pub const MAX_POINTS_PER_GUIDE: usize = 256;
/// Maximum allowed control knots per master guide.
pub const MAX_CONTROL_KNOT_COUNT: usize = 128;
/// Maximum allowed child strands emitted per master guide.
pub const MAX_CHILDREN_PER_GUIDE: usize = 64;

/// Errors produced during guide or child strand generation.
#[derive(Debug, Error, PartialEq)]
pub enum GuideError {
    #[error(
        "master guide count {0} out of supported range [{MIN_MASTER_GUIDE_COUNT}, {MAX_MASTER_GUIDE_COUNT}]"
    )]
    InvalidMasterGuideCount(usize),
    #[error("strand samples must be at least 3, got {0}")]
    InvalidSampleCount(usize),
    #[error("strand length must be positive and finite, got {0}")]
    InvalidLength(f32),
    #[error("solid hair mesh index {index} out of bounds for vertex count {vertex_count}")]
    SolidMeshIndexOutOfBounds { index: u32, vertex_count: usize },
    #[error("guide parameter '{field}' is out of range or non-finite: {value}")]
    InvalidParam { field: &'static str, value: f32 },
}

/// Optional solid sculpted hair mesh used to bound and steer master guides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolidHairMesh {
    pub vertices: Vec<Vec3>,
    pub indices: Vec<[u32; 3]>,
}

impl SolidHairMesh {
    /// Validates vertex indices and constructs a solid hair volume descriptor.
    pub fn new(vertices: Vec<Vec3>, indices: Vec<[u32; 3]>) -> Result<Self, GuideError> {
        let vertex_count = vertices.len();
        for tri in &indices {
            for &idx in tri {
                if idx as usize >= vertex_count {
                    return Err(GuideError::SolidMeshIndexOutOfBounds {
                        index: idx,
                        vertex_count,
                    });
                }
            }
        }
        Ok(Self { vertices, indices })
    }

    /// Computes the bounding box enclosing the solid hair mesh.
    #[must_use]
    pub fn bounds(&self) -> Option<Aabb3> {
        Aabb3::from_points(&self.vertices)
    }

    /// Generates a deterministic synthetic solid hair shell around `scalp`
    /// useful for standalone validation and headless testing.
    #[must_use]
    pub fn synthetic_shell(scalp: &ScalpProxy, shell_thickness: f32, drape_length: f32) -> Self {
        let rings = 12usize;
        let segs = 20usize;
        let thickness = if shell_thickness.is_finite() {
            shell_thickness.max(0.015)
        } else {
            0.015
        };
        let drape = if drape_length.is_finite() {
            drape_length.max(0.08)
        } else {
            0.08
        };
        let mut vertices = Vec::with_capacity((rings + 1) * (segs + 1));
        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            let phi = v * std::f32::consts::PI * 0.78;
            let sin_p = phi.sin();
            let cos_p = phi.cos();
            for s in 0..=segs {
                let u = s as f32 / segs as f32;
                let theta = u * TAU;
                let back_weight = ((-theta.sin()) * 0.5 + 0.5).clamp(0.0, 1.0);
                let drop = v * v * drape * (0.35 + 0.65 * back_weight);
                let px = scalp.ellipsoid.center.x
                    + (scalp.ellipsoid.radii.x + thickness) * sin_p * theta.cos();
                let py =
                    scalp.ellipsoid.center.y + (scalp.ellipsoid.radii.y + thickness) * cos_p - drop;
                let pz = scalp.ellipsoid.center.z
                    + (scalp.ellipsoid.radii.z + thickness) * sin_p * theta.sin();
                vertices.push(Vec3::new(px, py, pz));
            }
        }
        let stride = segs + 1;
        let mut indices = Vec::with_capacity(rings * segs * 2);
        for r in 0..rings {
            for s in 0..segs {
                let a = (r * stride + s) as u32;
                let b = ((r + 1) * stride + s) as u32;
                let c = ((r + 1) * stride + s + 1) as u32;
                let d = (r * stride + s + 1) as u32;
                indices.push([a, d, b]);
                indices.push([d, c, b]);
            }
        }
        Self { vertices, indices }
    }
}

/// Configuration for macro guide and child strand synthesis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GuideConfig {
    /// Target count of master guides (clamped/validated within `580..=605`).
    pub master_guide_count: usize,
    /// Number of C2-resampled vertices along each master guide.
    pub points_per_guide: usize,
    /// Number of sparse macro control knots marched through the flow field.
    pub control_knot_count: usize,
    /// Base strand length (meters) for back/side locks.
    pub base_length: f32,
    /// Strand length (meters) for forehead bangs locks.
    pub bangs_length: f32,
    /// Child strands emitted per master guide.
    pub children_per_guide: usize,
    /// Fraction `[0.0, 1.0]` of child strands marked as flyaways.
    pub flyaway_ratio: f32,
    /// Radial clump envelope (meters) around each master guide.
    pub clump_radius: f32,
    /// Clump tip attraction strength `[0.0, 1.0]`.
    pub clump_tightness: f32,
    /// Helical wave/curl amplitude (meters).
    pub curl_amplitude: f32,
    /// Helical wave/curl turns along the strand.
    pub curl_frequency: f32,
    /// Minimum required clearance (meters) from scalp proxy surface.
    pub min_clearance: f32,
    /// Deterministic seed controlling jitter, curls, and flyaways.
    pub seed: u64,
}

impl Default for GuideConfig {
    fn default() -> Self {
        Self {
            master_guide_count: DEFAULT_MASTER_GUIDE_COUNT,
            points_per_guide: 16,
            control_knot_count: 8,
            base_length: 0.28,
            bangs_length: 0.11,
            children_per_guide: 4,
            flyaway_ratio: 0.14,
            clump_radius: 0.011,
            clump_tightness: 0.65,
            curl_amplitude: 0.0045,
            curl_frequency: 2.2,
            min_clearance: 0.0025,
            seed: 0x00A1_7A12_0001_0592,
        }
    }
}

impl GuideConfig {
    /// Validates configuration invariants before synthesis.
    pub fn validate(&self) -> Result<(), GuideError> {
        if !(MIN_MASTER_GUIDE_COUNT..=MAX_MASTER_GUIDE_COUNT).contains(&self.master_guide_count) {
            return Err(GuideError::InvalidMasterGuideCount(self.master_guide_count));
        }
        if !(3..=MAX_POINTS_PER_GUIDE).contains(&self.points_per_guide) {
            return Err(GuideError::InvalidSampleCount(self.points_per_guide));
        }
        if !(3..=MAX_CONTROL_KNOT_COUNT).contains(&self.control_knot_count) {
            return Err(GuideError::InvalidSampleCount(self.control_knot_count));
        }
        if self.children_per_guide > MAX_CHILDREN_PER_GUIDE {
            return Err(GuideError::InvalidSampleCount(self.children_per_guide));
        }
        if !self.base_length.is_finite() || self.base_length <= 0.0 {
            return Err(GuideError::InvalidLength(self.base_length));
        }
        if !self.bangs_length.is_finite() || self.bangs_length <= 0.0 {
            return Err(GuideError::InvalidLength(self.bangs_length));
        }
        if !self.flyaway_ratio.is_finite() || !(0.0..=1.0).contains(&self.flyaway_ratio) {
            return Err(GuideError::InvalidParam {
                field: "flyaway_ratio",
                value: self.flyaway_ratio,
            });
        }
        if !self.clump_radius.is_finite() || self.clump_radius < 0.0 {
            return Err(GuideError::InvalidParam {
                field: "clump_radius",
                value: self.clump_radius,
            });
        }
        if !self.clump_tightness.is_finite() || !(0.0..=1.0).contains(&self.clump_tightness) {
            return Err(GuideError::InvalidParam {
                field: "clump_tightness",
                value: self.clump_tightness,
            });
        }
        if !self.curl_amplitude.is_finite() || self.curl_amplitude < 0.0 {
            return Err(GuideError::InvalidParam {
                field: "curl_amplitude",
                value: self.curl_amplitude,
            });
        }
        if !self.curl_frequency.is_finite() || self.curl_frequency < 0.0 {
            return Err(GuideError::InvalidParam {
                field: "curl_frequency",
                value: self.curl_frequency,
            });
        }
        if !self.min_clearance.is_finite() || self.min_clearance < 0.0 {
            return Err(GuideError::InvalidParam {
                field: "min_clearance",
                value: self.min_clearance,
            });
        }
        Ok(())
    }
}

/// Macro C2-continuous master guide strand carrying XPBD/AVBD binding weights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MasterGuide {
    pub id: u32,
    pub control_points: Vec<Vec3>,
    pub points: Vec<Vec3>,
    pub tangents: Vec<Vec3>,
    pub widths: Vec<f32>,
    pub uv_root: [f32; 2],
    pub tie_group_id: u16,
    pub xpbd_bind_u: Vec<f32>,
    pub xpbd_surface_hold: Vec<f32>,
    pub is_bangs: bool,
    pub clump_radius: f32,
}

/// Deterministic child strand derived from a parent master guide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChildStrand {
    pub id: u32,
    pub parent_guide_id: u32,
    pub points: Vec<Vec3>,
    pub xpbd_bind_u: Vec<f32>,
    pub xpbd_surface_hold: Vec<f32>,
    pub tie_group_id: u16,
    pub is_flyaway: bool,
    pub random_id: f32,
}

/// Combined result of master guide + child strand generation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroomStrands {
    pub master_guides: Vec<MasterGuide>,
    pub child_strands: Vec<ChildStrand>,
}

/// Computes normalized XPBD/AVBD parametric coordinate `xpbd_bind_u` in `[0.0, 1.0]`.
#[must_use]
pub fn compute_xpbd_bind_u(vertex_index: usize, vertex_count: usize, tie_group_id: u16) -> f32 {
    if vertex_count <= 1 {
        return 0.0;
    }
    let linear = (vertex_index as f32 / (vertex_count - 1) as f32).clamp(0.0, 1.0);
    if tie_group_id != 0 {
        // Compress bind coordinate slightly near the root so gathered collar vertices
        // hold stiffer before transitioning smoothly into the swinging tail.
        let shaped = linear * (0.65 + 0.35 * linear);
        clamp01(shaped)
    } else {
        linear
    }
}

/// Computes surface-hold compliance factor in `[0.0, 1.0]` for XPBD/AVBD pinning.
#[must_use]
pub fn compute_xpbd_surface_hold(
    bind_u: f32,
    tie_group_id: u16,
    is_bangs: bool,
    braid_seam_weight: f32,
) -> f32 {
    let u = clamp01(bind_u);
    let base_decay = (1.0 - smoothstep(0.0, 0.72, u)).powf(1.35);
    let collar_boost = if tie_group_id != 0 {
        (1.0 - smoothstep(0.12, 0.38, u)) * 0.45
    } else {
        0.0
    };
    let bangs_boost = if is_bangs { 0.18 * (1.0 - u) } else { 0.0 };
    let braid_boost = clamp01(braid_seam_weight) * 0.25 * (1.0 - 0.6 * u);
    clamp01(base_decay + collar_boost + bangs_boost + braid_boost)
}

/// Evaluates a C2-continuous natural cubic spline through `knots` at
/// `sample_count` uniformly parameterized points (tridiagonal Thomas solver).
#[must_use]
pub fn eval_natural_cubic_spline(knots: &[Vec3], sample_count: usize) -> Vec<Vec3> {
    let n = knots.len();
    if n == 0 || sample_count == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![knots[0]; sample_count];
    }
    if n == 2 {
        return (0..sample_count)
            .map(|i| {
                let t = if sample_count <= 1 {
                    0.0
                } else {
                    i as f32 / (sample_count - 1) as f32
                };
                knots[0].lerp(knots[1], t)
            })
            .collect();
    }

    let m_x = solve_natural_cubic_1d(knots, 0);
    let m_y = solve_natural_cubic_1d(knots, 1);
    let m_z = solve_natural_cubic_1d(knots, 2);

    let segs = (n - 1) as f32;
    let mut out = Vec::with_capacity(sample_count);
    for i in 0..sample_count {
        let u = if sample_count <= 1 {
            0.0
        } else {
            (i as f32 / (sample_count - 1) as f32) * segs
        };
        let seg = (u.floor() as usize).min(n - 2);
        let t = (u - seg as f32).clamp(0.0, 1.0);
        let x = eval_cubic_segment(knots[seg].x, knots[seg + 1].x, m_x[seg], m_x[seg + 1], t);
        let y = eval_cubic_segment(knots[seg].y, knots[seg + 1].y, m_y[seg], m_y[seg + 1], t);
        let z = eval_cubic_segment(knots[seg].z, knots[seg + 1].z, m_z[seg], m_z[seg + 1], t);
        out.push(Vec3::new(x, y, z));
    }
    out
}

/// Evaluates a single uniform Catmull-Rom segment between `p1` and `p2`.
#[must_use]
pub fn eval_catmull_rom(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let u = t.clamp(0.0, 1.0);
    let u2 = u * u;
    let u3 = u2 * u;
    let c0 = -0.5 * u3 + u2 - 0.5 * u;
    let c1 = 1.5 * u3 - 2.5 * u2 + 1.0;
    let c2 = -1.5 * u3 + 2.0 * u2 + 0.5 * u;
    let c3 = 0.5 * u3 - 0.5 * u2;
    p0.scale(c0)
        .add(p1.scale(c1))
        .add(p2.scale(c2))
        .add(p3.scale(c3))
}

/// Computes the second-derivative jump magnitude across interior knots for a
/// sampled curve (diagnostic helper confirming C2 smoothness).
#[must_use]
pub fn max_curvature_step(points: &[Vec3]) -> f32 {
    if points.len() < 4 {
        return 0.0;
    }
    let mut max_step = 0.0_f32;
    let mut prev_dd = points[2].sub(points[1].scale(2.0)).add(points[0]);
    for i in 1..points.len() - 2 {
        let dd = points[i + 2].sub(points[i + 1].scale(2.0)).add(points[i]);
        let step = dd.dist(prev_dd);
        if step > max_step {
            max_step = step;
        }
        prev_dd = dd;
    }
    max_step
}

/// Generates macro C2 master guides and deterministic child strands with
/// optional solid-hair-mesh envelope guidance and strict scalp clearance.
pub fn generate_guides_and_children(
    scalp: &ScalpProxy,
    flow: &HairFlowField,
    mask: HairlineMask,
    solid_mesh: Option<&SolidHairMesh>,
    config: &GuideConfig,
) -> Result<GroomStrands, GuideError> {
    config.validate()?;
    let req_clearance = config.min_clearance.max(scalp.ellipsoid.min_clearance);
    let roots = sample_scalp_roots(scalp, mask, config.master_guide_count, config.seed);
    let solid_bounds = solid_mesh.and_then(SolidHairMesh::bounds);
    let mut rng = Rng64::new(config.seed ^ 0x517c_c1b7_2722_0a95);

    let mut master_guides = Vec::with_capacity(roots.len());
    let mut child_strands = Vec::with_capacity(roots.len() * config.children_per_guide);
    let mut next_child_id = 0u32;

    for (guide_idx, root) in roots.iter().enumerate() {
        let root_eval = flow.evaluate(root.position, root.normal);
        let is_bangs = root_eval.bangs_weight > 0.45 && root.unit_dir.z > 0.25;
        let len_jitter = 0.88 + rng.next_f32() * 0.24;
        let base_len = if is_bangs {
            config.bangs_length
        } else {
            config.base_length * (0.72 + 0.28 * (1.0 - root.unit_dir.y.max(0.0) * 0.35))
        };
        let strand_len = base_len * len_jitter;
        let step_len = strand_len / (config.control_knot_count - 1) as f32;

        let mut control_points = Vec::with_capacity(config.control_knot_count);
        let mut cur_pos = scalp.enforce_point_clearance(root.position, req_clearance);
        let mut prev_dir = root_eval.tangent;
        let mut tie_group_id = root_eval.tie_group_id;
        let mut braid_weight_sum = root_eval.braid_seam_weight;
        control_points.push(cur_pos);

        for knot_i in 1..config.control_knot_count {
            let frac = knot_i as f32 / (config.control_knot_count - 1) as f32;
            let q = scalp.query_clearance(cur_pos);
            let eval = flow.evaluate(cur_pos, q.normal);
            if tie_group_id == 0 && eval.tie_group_id != 0 {
                tie_group_id = eval.tie_group_id;
            }
            braid_weight_sum += eval.braid_seam_weight;

            let mut dir = prev_dir.lerp(eval.tangent, 0.58).normalized_or(prev_dir);
            // Smoothly pull strands inside a ponytail gather collar toward the ring anchor.
            if let Some(anchor) = eval.tie_anchor {
                let collar_pull =
                    smoothstep(0.0, 0.55, frac) * (1.0 - smoothstep(0.55, 0.95, frac));
                let to_anchor = anchor.sub(cur_pos).normalized_or(dir);
                dir = dir
                    .lerp(to_anchor, collar_pull * eval.tie_weight * 0.65)
                    .normalized_or(dir);
            }
            // Add slight gravity droop toward tips while preserving forehead bangs arc.
            let grav_blend = if is_bangs { frac * 0.25 } else { frac * 0.42 };
            dir = dir.lerp(flow.gravity_dir, grav_blend).normalized_or(dir);

            let mut next_pos = cur_pos.add(dir.scale(step_len));

            // Respect optional solid hair volume outer envelope (soft clamp).
            if let Some(bounds) = solid_bounds {
                let padded = bounds.expand_margin(0.015);
                if !padded.contains(next_pos) {
                    let clamped = Vec3::new(
                        next_pos.x.clamp(padded.min.x, padded.max.x),
                        next_pos.y.clamp(padded.min.y, padded.max.y),
                        next_pos.z.clamp(padded.min.z, padded.max.z),
                    );
                    next_pos = next_pos.lerp(clamped, 0.5);
                }
            }

            // Enforce strict scalp proxy clearance on every control knot.
            next_pos = scalp.enforce_point_clearance(next_pos, req_clearance);
            prev_dir = next_pos.sub(cur_pos).normalized_or(dir);
            cur_pos = next_pos;
            control_points.push(cur_pos);
        }

        // Resample macro skeleton using C2-continuous natural cubic spline.
        let mut points = eval_natural_cubic_spline(&control_points, config.points_per_guide);
        scalp.enforce_strand_clearance(&mut points, req_clearance);

        let avg_braid = braid_weight_sum / config.control_knot_count as f32;
        let pt_count = points.len();
        let mut tangents = Vec::with_capacity(pt_count);
        let mut widths = Vec::with_capacity(pt_count);
        let mut xpbd_bind_u = Vec::with_capacity(pt_count);
        let mut xpbd_surface_hold = Vec::with_capacity(pt_count);

        for i in 0..pt_count {
            let tan = if i == 0 {
                points[1].sub(points[0])
            } else if i + 1 == pt_count {
                points[i].sub(points[i - 1])
            } else {
                points[i + 1].sub(points[i - 1])
            }
            .normalized_or(Vec3::new(0.0, -1.0, 0.0));
            tangents.push(tan);

            let bind_u = compute_xpbd_bind_u(i, pt_count, tie_group_id);
            let hold = compute_xpbd_surface_hold(bind_u, tie_group_id, is_bangs, avg_braid);
            xpbd_bind_u.push(bind_u);
            xpbd_surface_hold.push(hold);

            let taper = 1.0 - smoothstep(0.55, 1.0, bind_u) * 0.68;
            let width = config.clump_radius * (if is_bangs { 1.4 } else { 1.9 }) * taper;
            widths.push(width.max(0.002));
        }

        let guide_id = guide_idx as u32;
        // Generate deterministic child strands around this master guide.
        for child_slot in 0..config.children_per_guide {
            let random_id = rng.next_f32();
            let is_flyaway = random_id < config.flyaway_ratio.clamp(0.0, 1.0);
            let base_angle = (child_slot as f32 / config.children_per_guide.max(1) as f32) * TAU
                + rng.next_signed() * 0.45;
            let radial_scale = if is_flyaway {
                1.35 + rng.next_f32() * 0.85
            } else {
                0.28 + rng.next_f32() * 0.72
            };
            let phase = rng.next_f32() * TAU;
            let curl_amp = config.curl_amplitude * (if is_flyaway { 1.55 } else { 1.0 });
            let curl_freq = config.curl_frequency * (0.85 + rng.next_f32() * 0.35);

            let mut c_points = Vec::with_capacity(pt_count);
            for i in 0..pt_count {
                let u = xpbd_bind_u[i];
                let (b1, b2) = tangents[i].orthonormal_basis();
                // Tighter near root and tip when clumped; wider flare for flyaways.
                let clump_env = if is_flyaway {
                    0.35 + 0.65 * smoothstep(0.0, 0.75, u)
                } else {
                    let tip_pinch = 1.0 - config.clump_tightness * smoothstep(0.35, 1.0, u);
                    0.25 + 0.75 * tip_pinch
                };
                let swirl_angle = base_angle + phase + u * curl_freq * TAU;
                let offset_r = config.clump_radius * radial_scale * clump_env + curl_amp * u.sin();
                let offset = b1
                    .scale(swirl_angle.cos() * offset_r)
                    .add(b2.scale(swirl_angle.sin() * offset_r));
                let p = scalp.enforce_point_clearance(points[i].add(offset), req_clearance);
                c_points.push(p);
            }
            scalp.enforce_strand_clearance(&mut c_points, req_clearance);

            child_strands.push(ChildStrand {
                id: next_child_id,
                parent_guide_id: guide_id,
                points: c_points,
                xpbd_bind_u: xpbd_bind_u.clone(),
                xpbd_surface_hold: xpbd_surface_hold.clone(),
                tie_group_id,
                is_flyaway,
                random_id,
            });
            next_child_id += 1;
        }

        master_guides.push(MasterGuide {
            id: guide_id,
            control_points,
            points,
            tangents,
            widths,
            uv_root: root.uv,
            tie_group_id,
            xpbd_bind_u,
            xpbd_surface_hold,
            is_bangs,
            clump_radius: config.clump_radius,
        });
    }

    Ok(GroomStrands {
        master_guides,
        child_strands,
    })
}

/// Solves natural cubic spline second derivatives `M[0..n]` (`M[0] = M[n-1] = 0`)
/// for uniform knot spacing `h = 1.0` using the tridiagonal Thomas algorithm.
fn solve_natural_cubic_1d(knots: &[Vec3], axis: usize) -> Vec<f32> {
    let n = knots.len();
    let mut m = vec![0.0_f32; n];
    if n < 3 {
        return m;
    }
    let interior = n - 2;
    let mut c_prime = vec![0.0_f32; interior];
    let mut d_prime = vec![0.0_f32; interior];

    for i in 0..interior {
        let y_prev = knots[i].axis(axis);
        let y_curr = knots[i + 1].axis(axis);
        let y_next = knots[i + 2].axis(axis);
        let rhs = 6.0 * (y_next - 2.0 * y_curr + y_prev);
        if i == 0 {
            let denom = 4.0_f32;
            c_prime[i] = 1.0 / denom;
            d_prime[i] = rhs / denom;
        } else {
            let denom = 4.0 - c_prime[i - 1];
            c_prime[i] = 1.0 / denom;
            d_prime[i] = (rhs - d_prime[i - 1]) / denom;
        }
    }

    m[n - 2] = d_prime[interior - 1];
    for i in (0..interior - 1).rev() {
        m[i + 1] = d_prime[i] - c_prime[i] * m[i + 2];
    }
    m
}

/// Evaluates one unit-interval (`h = 1.0`) natural cubic spline segment.
fn eval_cubic_segment(y0: f32, y1: f32, m0: f32, m1: f32, t: f32) -> f32 {
    let a = 1.0 - t;
    let b = t;
    a * y0 + b * y1 + ((a * a * a - a) * m0 + (b * b * b - b) * m1) * (1.0 / 6.0)
}
