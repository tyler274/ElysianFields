//! Deterministic 120 Hz XPBD Cosserat hair strand simulation.

use serde::{Deserialize, Serialize};

use crate::memory::{SimError, SimulationArenaBudget};

/// Fixed simulation timestep (120 Hz).
pub const FIXED_DT: f32 = 1.0 / 120.0;

/// Maximum substeps allowed per deterministic solver step.
pub const MAX_SUBSTEPS: usize = 64;

const EPS_LEN: f32 = 1.0e-6;
const EPS_WEIGHT: f32 = 1.0e-12;
const IDENTITY_QUAT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// Anatomical anchoring region for a hair strand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HairSupportZone {
    /// Crown and scalp anchor zone.
    Head,
    /// Side temple and bangs anchor zone.
    Temple,
    /// Upper torso front support zone.
    Chest,
    /// Upper back and shoulder support zone.
    Back,
}

/// Finite capsule collider for deterministic SDF contact projection.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BodyCapsule {
    /// First endpoint of the capsule medial segment.
    pub center_a: [f32; 3],
    /// Second endpoint of the capsule medial segment.
    pub center_b: [f32; 3],
    /// Non-negative capsule radius in meters.
    pub radius: f32,
}

impl BodyCapsule {
    /// Validate that endpoints are finite and radius is finite and non-negative.
    pub fn validate(&self) -> Result<(), SimError> {
        if !is_finite3(self.center_a) || !is_finite3(self.center_b) {
            return Err(SimError::InvalidInput("capsule endpoints must be finite"));
        }
        if !self.radius.is_finite() || self.radius < 0.0 {
            return Err(SimError::InvalidInput(
                "capsule radius must be finite and non-negative",
            ));
        }
        Ok(())
    }

    /// Project `point` outside the capsule surface plus `margin`.
    pub fn project_point(&self, point: [f32; 3], margin: f32) -> [f32; 3] {
        let radius = if self.radius.is_finite() {
            self.radius.max(0.0)
        } else {
            0.0
        };
        let safe_margin = if margin.is_finite() {
            margin.max(0.0)
        } else {
            0.0
        };
        let min_dist = radius + safe_margin;

        let ab = sub3(self.center_b, self.center_a);
        if !is_finite3(point) {
            if is_finite3(self.center_a) && is_finite3(ab) && min_dist.is_finite() {
                let candidate = add3(self.center_a, scale3(fallback_normal(ab), min_dist));
                if is_finite3(candidate) {
                    return candidate;
                }
            }
            return [0.0, 0.0, 0.0];
        }

        let ab_len_sq = dot3(ab, ab);
        let t = if ab_len_sq.is_finite() && ab_len_sq > EPS_WEIGHT {
            (dot3(sub3(point, self.center_a), ab) / ab_len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let closest = add3(self.center_a, scale3(ab, t));

        let delta = sub3(point, closest);
        let dist_sq = dot3(delta, delta);
        if dist_sq.is_finite() && dist_sq >= min_dist * min_dist {
            return point;
        }

        if dist_sq.is_finite() && dist_sq > EPS_WEIGHT {
            let dist = dist_sq.sqrt();
            add3(closest, scale3(delta, min_dist / dist))
        } else {
            let fallback_dir = fallback_normal(ab);
            add3(closest, scale3(fallback_dir, min_dist))
        }
    }

    /// Signed distance from `point` to the capsule surface (negative means penetration).
    pub fn signed_distance(&self, point: [f32; 3]) -> f32 {
        let ab = sub3(self.center_b, self.center_a);
        let ab_len_sq = dot3(ab, ab);
        let t = if ab_len_sq.is_finite() && ab_len_sq > EPS_WEIGHT {
            (dot3(sub3(point, self.center_a), ab) / ab_len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let closest = add3(self.center_a, scale3(ab, t));
        let radius = if self.radius.is_finite() {
            self.radius.max(0.0)
        } else {
            0.0
        };
        len3(sub3(point, closest)) - radius
    }
}

/// Single Cosserat hair particle with position history and unit frame quaternion.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HairNode {
    /// Current world-space node position.
    pub pos: [f32; 3],
    /// Previous substep position for position-based velocity integration.
    pub prev_pos: [f32; 3],
    /// Unit material frame quaternion (`[x, y, z, w]`).
    pub orientation_quat: [f32; 4],
    /// Inverse mass (`0.0` for pinned root nodes).
    pub inv_mass: f32,
}

/// Ordered chain of Cosserat nodes representing a single hair strand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HairStrand {
    /// Support anchor zone on the character rig.
    pub support: HairSupportZone,
    /// Rest distance between adjacent strand nodes.
    pub segment_length: f32,
    /// XPBD stretch compliance (m/N; `0.0` is maximally stiff).
    pub stretch_compliance: f32,
    /// XPBD bend compliance controlling 2-hop curvature and orientation alignment.
    pub bend_compliance: f32,
    /// Ordered nodes from root (`nodes[0]`) to tip.
    pub nodes: Vec<HairNode>,
}

impl HairStrand {
    /// Count distance plus 2-hop bend constraints generated by this strand.
    pub fn constraint_count(&self) -> usize {
        let stretch = self.nodes.len().saturating_sub(1);
        let bend = self.nodes.len().saturating_sub(2);
        stretch.saturating_add(bend)
    }

    fn validate(&self) -> Result<(), SimError> {
        if !self.segment_length.is_finite() || self.segment_length <= 0.0 {
            return Err(SimError::InvalidInput(
                "hair segment_length must be finite and positive",
            ));
        }
        if !self.stretch_compliance.is_finite() || self.stretch_compliance < 0.0 {
            return Err(SimError::InvalidInput(
                "hair stretch_compliance must be finite and non-negative",
            ));
        }
        if !self.bend_compliance.is_finite() || self.bend_compliance < 0.0 {
            return Err(SimError::InvalidInput(
                "hair bend_compliance must be finite and non-negative",
            ));
        }
        for node in &self.nodes {
            if !is_finite3(node.pos) || !is_finite3(node.prev_pos) {
                return Err(SimError::InvalidInput("hair node positions must be finite"));
            }
            if !is_finite4(node.orientation_quat) {
                return Err(SimError::InvalidInput(
                    "hair node orientation quaternion must be finite",
                ));
            }
            if !node.inv_mass.is_finite() || node.inv_mass < 0.0 {
                return Err(SimError::InvalidInput(
                    "hair node inv_mass must be finite and non-negative",
                ));
            }
        }
        Ok(())
    }
}

/// Deterministic XPBD Cosserat hair solver bounded by [`SimulationArenaBudget`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HairSolver {
    /// Hard arena caps checked before stepping or inserting strands.
    pub budget: SimulationArenaBudget,
    /// Active hair strands simulated by the solver.
    pub strands: Vec<HairStrand>,
    /// Per-frame velocity damping factor in `[0.0, 1.0]`.
    pub damping: f32,
    /// Extra skin clearance added during capsule SDF contact projection.
    pub collision_margin: f32,
}

impl HairSolver {
    /// Create an empty hair solver with the given arena budget.
    pub const fn new(budget: SimulationArenaBudget) -> Self {
        Self {
            budget,
            strands: Vec::new(),
            damping: 0.985,
            collision_margin: 0.002,
        }
    }

    /// Validate and append a strand, failing closed when budget caps would be exceeded.
    pub fn add_strand(&mut self, strand: HairStrand) -> Result<(), SimError> {
        strand.validate()?;
        let new_nodes = self
            .total_nodes()
            .checked_add(strand.nodes.len())
            .ok_or(SimError::InvalidInput("hair node count overflow"))?;
        let new_constraints = self
            .total_constraints()
            .checked_add(strand.constraint_count())
            .ok_or(SimError::InvalidInput("hair constraint count overflow"))?;
        self.budget.validate_hair_nodes(new_nodes)?;
        self.budget.validate_constraints(new_constraints)?;
        self.strands.push(strand);
        Ok(())
    }

    /// Total number of nodes across all registered strands.
    pub fn total_nodes(&self) -> usize {
        self.strands
            .iter()
            .fold(0usize, |acc, s| acc.saturating_add(s.nodes.len()))
    }

    /// Total number of stretch and bend constraints across all registered strands.
    pub fn total_constraints(&self) -> usize {
        self.strands
            .iter()
            .fold(0usize, |acc, s| acc.saturating_add(s.constraint_count()))
    }

    /// Advance all hair strands by one `FIXED_DT` frame split across `substeps`.
    pub fn step(
        &mut self,
        gravity: [f32; 3],
        capsules: &[BodyCapsule],
        substeps: usize,
    ) -> Result<(), SimError> {
        if substeps == 0 || substeps > MAX_SUBSTEPS {
            return Err(SimError::InvalidInput("substeps must be in 1..=64"));
        }
        if !is_finite3(gravity) {
            return Err(SimError::InvalidInput("gravity must be finite"));
        }
        for capsule in capsules {
            capsule.validate()?;
        }

        let total_nodes = self.total_nodes();
        let total_constraints = self.total_constraints();
        self.budget.validate_hair_nodes(total_nodes)?;
        self.budget.validate_constraints(total_constraints)?;

        for strand in &self.strands {
            strand.validate()?;
        }

        let dt = FIXED_DT / substeps as f32;
        let frame_damp = if self.damping.is_finite() {
            self.damping.clamp(0.0, 1.0)
        } else {
            0.985
        };
        let sub_damp = frame_damp.powf(1.0 / substeps as f32);
        let margin = if self.collision_margin.is_finite() {
            self.collision_margin.max(0.0)
        } else {
            0.0
        };

        let mut max_segments = 0usize;
        for strand in &self.strands {
            max_segments = max_segments.max(strand.nodes.len().saturating_sub(1));
        }
        let mut stretch_lambdas = vec![0.0_f32; max_segments];
        let mut bend_lambdas = vec![0.0_f32; max_segments];

        for _ in 0..substeps {
            for strand in &mut self.strands {
                let n = strand.nodes.len();
                if n == 0 {
                    continue;
                }

                // 1. Semi-implicit position-based prediction.
                for node in &mut strand.nodes {
                    if node.inv_mass <= 0.0 {
                        node.prev_pos = node.pos;
                        node.orientation_quat = normalize_quat_or_identity(node.orientation_quat);
                        continue;
                    }
                    let vel = scale3(sub3(node.pos, node.prev_pos), sub_damp / dt);
                    let next_vel = add3(vel, scale3(gravity, dt));
                    let next_pos = add3(node.pos, scale3(next_vel, dt));
                    node.prev_pos = node.pos;
                    node.pos = if is_finite3(next_pos) {
                        next_pos
                    } else {
                        node.prev_pos
                    };
                }

                // 2. XPBD stretch-shear distance constraints.
                let seg_count = n.saturating_sub(1);
                let stretch_alpha = strand.stretch_compliance / (dt * dt);
                for lambda in &mut stretch_lambdas[..seg_count] {
                    *lambda = 0.0;
                }
                for (i, lambda) in stretch_lambdas[..seg_count].iter_mut().enumerate() {
                    solve_distance_constraint(
                        &mut strand.nodes,
                        i,
                        i + 1,
                        strand.segment_length,
                        stretch_alpha,
                        lambda,
                    );
                }

                // 3. XPBD 2-hop bend curvature constraints.
                let bend_count = n.saturating_sub(2);
                let bend_alpha = strand.bend_compliance / (dt * dt);
                let rest_bend = 2.0 * strand.segment_length;
                for lambda in &mut bend_lambdas[..bend_count] {
                    *lambda = 0.0;
                }
                for (i, lambda) in bend_lambdas[..bend_count].iter_mut().enumerate() {
                    solve_distance_constraint(
                        &mut strand.nodes,
                        i,
                        i + 2,
                        rest_bend,
                        bend_alpha,
                        lambda,
                    );
                }

                // 4. Capsule SDF contact projection for movable nodes.
                for node in &mut strand.nodes {
                    if node.inv_mass <= 0.0 {
                        continue;
                    }
                    let mut p = node.pos;
                    for capsule in capsules {
                        p = capsule.project_point(p, margin);
                    }
                    node.pos = if is_finite3(p) { p } else { node.prev_pos };
                }

                // 5. Re-enforce stretch briefly after projection? Keep strictly non-penetrating
                // while updating Cosserat material frames via parallel transport.
                update_cosserat_orientations(&mut strand.nodes, strand.bend_compliance);
            }
        }

        Ok(())
    }
}

fn solve_distance_constraint(
    nodes: &mut [HairNode],
    idx_a: usize,
    idx_b: usize,
    rest_length: f32,
    alpha_tilde: f32,
    lambda: &mut f32,
) {
    let w_a = nodes[idx_a].inv_mass;
    let w_b = nodes[idx_b].inv_mass;
    let w_sum = w_a + w_b + alpha_tilde;
    if w_a + w_b <= EPS_WEIGHT || w_sum <= EPS_WEIGHT {
        return;
    }

    let delta = sub3(nodes[idx_b].pos, nodes[idx_a].pos);
    let dist = len3(delta);
    if !dist.is_finite() || dist <= EPS_LEN {
        return;
    }
    let constraint = dist - rest_length;
    let d_lambda = (-constraint - alpha_tilde * *lambda) / w_sum;
    if !d_lambda.is_finite() {
        return;
    }
    *lambda += d_lambda;

    let grad = scale3(delta, 1.0 / dist);
    if w_a > 0.0 {
        let candidate = sub3(nodes[idx_a].pos, scale3(grad, d_lambda * w_a));
        if is_finite3(candidate) {
            nodes[idx_a].pos = candidate;
        }
    }
    if w_b > 0.0 {
        let candidate = add3(nodes[idx_b].pos, scale3(grad, d_lambda * w_b));
        if is_finite3(candidate) {
            nodes[idx_b].pos = candidate;
        }
    }
}

fn update_cosserat_orientations(nodes: &mut [HairNode], bend_compliance: f32) {
    let n = nodes.len();
    if n == 0 {
        return;
    }
    if n == 1 {
        nodes[0].orientation_quat = normalize_quat_or_identity(nodes[0].orientation_quat);
        return;
    }

    // Higher bend compliance softens rotational alignment; zero compliance snaps cleanly to tangent.
    let align_blend = (1.0 / (1.0 + bend_compliance * 100.0)).clamp(0.15, 1.0);
    let reference_axis = [0.0, -1.0, 0.0];

    for i in 0..(n - 1) {
        let prev_q = normalize_quat_or_identity(nodes[i].orientation_quat);
        let seg = sub3(nodes[i + 1].pos, nodes[i].pos);
        let seg_len = len3(seg);
        if seg_len <= EPS_LEN || !seg_len.is_finite() {
            nodes[i].orientation_quat = prev_q;
            continue;
        }
        let target_dir = scale3(seg, 1.0 / seg_len);
        let current_dir = quat_rotate_vec(prev_q, reference_axis);
        let dq = quat_from_two_vectors(current_dir, target_dir);
        let transported = normalize_quat_or_identity(quat_mul(dq, prev_q));
        nodes[i].orientation_quat = nlerp_quat(prev_q, transported, align_blend);
    }

    nodes[n - 1].orientation_quat = normalize_quat_or_identity(nodes[n - 2].orientation_quat);
}

#[inline]
pub(crate) fn is_finite3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

#[inline]
fn is_finite4(v: [f32; 4]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite() && v[3].is_finite()
}

#[inline]
pub(crate) fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
pub(crate) fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
pub(crate) fn scale3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
pub(crate) fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub(crate) fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
pub(crate) fn len3(a: [f32; 3]) -> f32 {
    if !is_finite3(a) {
        return f32::NAN;
    }
    let x = f64::from(a[0]);
    let y = f64::from(a[1]);
    let z = f64::from(a[2]);
    (x * x + y * y + z * z).sqrt() as f32
}

fn fallback_normal(axis: [f32; 3]) -> [f32; 3] {
    let candidate = cross3(axis, [1.0, 0.0, 0.0]);
    let c_len = len3(candidate);
    if c_len > EPS_LEN && c_len.is_finite() {
        scale3(candidate, 1.0 / c_len)
    } else {
        let alt = cross3(axis, [0.0, 1.0, 0.0]);
        let a_len = len3(alt);
        if a_len > EPS_LEN && a_len.is_finite() {
            scale3(alt, 1.0 / a_len)
        } else {
            [0.0, 1.0, 0.0]
        }
    }
}

fn normalize_quat_or_identity(q: [f32; 4]) -> [f32; 4] {
    if !is_finite4(q) {
        return IDENTITY_QUAT;
    }
    let x = f64::from(q[0]);
    let y = f64::from(q[1]);
    let z = f64::from(q[2]);
    let w = f64::from(q[3]);
    let norm_sq = x * x + y * y + z * z + w * w;
    if !norm_sq.is_finite() || norm_sq <= f64::from(EPS_WEIGHT) {
        return IDENTITY_QUAT;
    }
    let inv = 1.0_f64 / norm_sq.sqrt();
    [
        (x * inv) as f32,
        (y * inv) as f32,
        (z * inv) as f32,
        (w * inv) as f32,
    ]
}

fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn quat_rotate_vec(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let qv = [q[0], q[1], q[2]];
    let t = scale3(cross3(qv, v), 2.0);
    add3(v, add3(scale3(t, q[3]), cross3(qv, t)))
}

fn quat_from_two_vectors(from: [f32; 3], to: [f32; 3]) -> [f32; 4] {
    let fl = len3(from);
    let tl = len3(to);
    if fl <= EPS_LEN || tl <= EPS_LEN || !fl.is_finite() || !tl.is_finite() {
        return IDENTITY_QUAT;
    }
    let f = scale3(from, 1.0 / fl);
    let t = scale3(to, 1.0 / tl);
    let d = dot3(f, t);
    if d >= 1.0 - 1.0e-6 {
        return IDENTITY_QUAT;
    }
    if d <= -1.0 + 1.0e-6 {
        let axis = fallback_normal(f);
        return [axis[0], axis[1], axis[2], 0.0];
    }
    let c = cross3(f, t);
    normalize_quat_or_identity([c[0], c[1], c[2], 1.0 + d])
}

fn nlerp_quat(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let sign = if dot < 0.0 { -1.0 } else { 1.0 };
    let blended = [
        a[0] + (b[0] * sign - a[0]) * t,
        a[1] + (b[1] * sign - a[1]) * t,
        a[2] + (b[2] * sign - a[2]) * t,
        a[3] + (b[3] * sign - a[3]) * t,
    ];
    normalize_quat_or_identity(blended)
}
