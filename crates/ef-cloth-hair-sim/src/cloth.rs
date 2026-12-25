//! Deterministic 120 Hz XPBD panel garment cloth simulation.

use serde::{Deserialize, Serialize};

use crate::hair::{BodyCapsule, FIXED_DT, add3, cross3, dot3, is_finite3, len3, scale3, sub3};
use crate::memory::{SimError, SimulationArenaBudget};

const EPS_WEIGHT: f32 = 1.0e-12;
const MIN_AREA_STRETCH: f32 = 1.0e-6;

/// Single garment mesh vertex. Pinned vertices use `inv_mass == 0.0`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClothVertex {
    /// Current world-space position.
    pub pos: [f32; 3],
    /// Previous substep position for velocity recovery.
    pub prev_pos: [f32; 3],
    /// Inverse mass (`0.0` marks a permanently pinned vertex).
    pub inv_mass: f32,
}

/// XPBD edge distance constraint between two vertices within a [`GarmentPanel`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClothEdgeConstraint {
    /// Index of first endpoint vertex.
    pub a: usize,
    /// Index of second endpoint vertex.
    pub b: usize,
    /// Rest length between endpoints in meters.
    pub rest_length: f32,
    /// XPBD compliance (`0.0` is maximally stiff).
    pub compliance: f32,
}

/// Single stitched pattern panel forming part of a character garment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GarmentPanel {
    /// Logical panel identifier (for example `"skirt_front"` or `"sleeve_left"`).
    pub id: String,
    /// Rest material thickness in meters.
    pub thickness: f32,
    /// Total rest UV-space surface area in square meters.
    pub rest_uv_area: f32,
    /// Panel vertices.
    pub vertices: Vec<ClothVertex>,
    /// Indexed triangle faces referencing `vertices`.
    pub triangles: Vec<[usize; 3]>,
    /// Edge stretch and shear constraints referencing `vertices`.
    pub edges: Vec<ClothEdgeConstraint>,
}

impl GarmentPanel {
    fn validate(&self) -> Result<(), SimError> {
        if !self.thickness.is_finite() || self.thickness < 0.0 {
            return Err(SimError::InvalidInput(
                "panel thickness must be finite and non-negative",
            ));
        }
        if !self.rest_uv_area.is_finite() || self.rest_uv_area <= 0.0 {
            return Err(SimError::InvalidInput(
                "panel rest_uv_area must be finite and positive",
            ));
        }
        let v_len = self.vertices.len();
        for v in &self.vertices {
            if !is_finite3(v.pos) || !is_finite3(v.prev_pos) {
                return Err(SimError::InvalidInput(
                    "cloth vertex positions must be finite",
                ));
            }
            if !v.inv_mass.is_finite() || v.inv_mass < 0.0 {
                return Err(SimError::InvalidInput(
                    "cloth vertex inv_mass must be finite and non-negative",
                ));
            }
        }
        for tri in &self.triangles {
            if tri[0] >= v_len || tri[1] >= v_len || tri[2] >= v_len {
                return Err(SimError::InvalidInput("panel triangle index out of bounds"));
            }
        }
        for edge in &self.edges {
            if edge.a >= v_len || edge.b >= v_len || edge.a == edge.b {
                return Err(SimError::InvalidInput(
                    "panel edge indices must be valid and distinct",
                ));
            }
            if !edge.rest_length.is_finite() || edge.rest_length <= 0.0 {
                return Err(SimError::InvalidInput(
                    "edge rest_length must be finite and positive",
                ));
            }
            if !edge.compliance.is_finite() || edge.compliance < 0.0 {
                return Err(SimError::InvalidInput(
                    "edge compliance must be finite and non-negative",
                ));
            }
        }
        Ok(())
    }
}

/// Compute the finite, strictly positive area stretch ratio (`current_area / rest_area`).
pub fn compute_triangle_area_stretch(
    v0: [f32; 3],
    v1: [f32; 3],
    v2: [f32; 3],
    rest_area: f32,
) -> f32 {
    if !is_finite3(v0) || !is_finite3(v1) || !is_finite3(v2) {
        return 1.0;
    }
    if !rest_area.is_finite() || rest_area <= EPS_WEIGHT {
        return 1.0;
    }
    let e1 = sub3(v1, v0);
    let e2 = sub3(v2, v0);
    let current_area = 0.5 * len3(cross3(e1, e2));
    if !current_area.is_finite() {
        return 1.0;
    }
    let ratio = current_area / rest_area;
    if !ratio.is_finite() || ratio <= MIN_AREA_STRETCH {
        MIN_AREA_STRETCH
    } else {
        ratio
    }
}

/// Deterministic 120 Hz XPBD cloth solver bounded by [`SimulationArenaBudget`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClothSolver {
    /// Hard arena caps checked before stepping or adding panels.
    pub budget: SimulationArenaBudget,
    /// Registered garment panels.
    pub panels: Vec<GarmentPanel>,
    /// Per-frame velocity damping factor in `[0.0, 1.0]`.
    pub damping: f32,
    /// Surface clearance applied during capsule SDF contact projection.
    pub collision_margin: f32,
    /// Substep count used to split each `FIXED_DT` frame.
    pub substeps: usize,
}

impl ClothSolver {
    /// Create an empty cloth solver with the given arena budget.
    pub const fn new(budget: SimulationArenaBudget) -> Self {
        Self {
            budget,
            panels: Vec::new(),
            damping: 0.985,
            collision_margin: 0.002,
            substeps: 4,
        }
    }

    /// Validate and register a garment panel, failing closed when hard caps are exceeded.
    pub fn add_panel(&mut self, panel: GarmentPanel) -> Result<(), SimError> {
        panel.validate()?;
        let new_panels = self
            .panels
            .len()
            .checked_add(1)
            .ok_or(SimError::InvalidInput("panel count overflow"))?;
        let new_vertices = self
            .total_vertices()
            .checked_add(panel.vertices.len())
            .ok_or(SimError::InvalidInput("cloth vertex count overflow"))?;
        let new_constraints = self
            .total_constraints()
            .checked_add(panel.edges.len())
            .ok_or(SimError::InvalidInput("cloth constraint count overflow"))?;
        self.budget.validate_panels(new_panels)?;
        self.budget.validate_cloth_vertices(new_vertices)?;
        self.budget.validate_constraints(new_constraints)?;
        self.panels.push(panel);
        Ok(())
    }

    /// Total vertices across all registered panels.
    pub fn total_vertices(&self) -> usize {
        self.panels
            .iter()
            .fold(0usize, |acc, p| acc.saturating_add(p.vertices.len()))
    }

    /// Total edge constraints across all registered panels.
    pub fn total_constraints(&self) -> usize {
        self.panels
            .iter()
            .fold(0usize, |acc, p| acc.saturating_add(p.edges.len()))
    }

    /// Advance all garment panels by one `FIXED_DT` (120 Hz) frame.
    pub fn step(&mut self, gravity: [f32; 3], capsules: &[BodyCapsule]) -> Result<(), SimError> {
        if self.substeps == 0 {
            return Err(SimError::InvalidInput("substeps must be at least 1"));
        }
        if !is_finite3(gravity) {
            return Err(SimError::InvalidInput("gravity must be finite"));
        }
        for capsule in capsules {
            capsule.validate()?;
        }

        self.budget.validate_panels(self.panels.len())?;
        self.budget.validate_cloth_vertices(self.total_vertices())?;
        self.budget.validate_constraints(self.total_constraints())?;

        for panel in &self.panels {
            panel.validate()?;
        }

        let dt = FIXED_DT / self.substeps as f32;
        let frame_damp = if self.damping.is_finite() {
            self.damping.clamp(0.0, 1.0)
        } else {
            0.985
        };
        let sub_damp = frame_damp.powf(1.0 / self.substeps as f32);
        let margin = if self.collision_margin.is_finite() {
            self.collision_margin.max(0.0)
        } else {
            0.0
        };

        let max_edges = self.panels.iter().map(|p| p.edges.len()).max().unwrap_or(0);
        let mut lambdas = vec![0.0_f32; max_edges];

        for _ in 0..self.substeps {
            for panel in &mut self.panels {
                // 1. Predict movable vertices; pinned vertices (`inv_mass == 0.0`) remain invariant.
                for v in &mut panel.vertices {
                    if v.inv_mass <= 0.0 {
                        continue;
                    }
                    let vel = scale3(sub3(v.pos, v.prev_pos), sub_damp / dt);
                    let next_vel = add3(vel, scale3(gravity, dt));
                    let next_pos = add3(v.pos, scale3(next_vel, dt));
                    v.prev_pos = v.pos;
                    v.pos = if is_finite3(next_pos) {
                        next_pos
                    } else {
                        v.prev_pos
                    };
                }

                // 2. Solve XPBD edge constraints.
                let edge_count = panel.edges.len();
                for lambda in &mut lambdas[..edge_count] {
                    *lambda = 0.0;
                }
                for (edge, lambda) in panel.edges.iter().zip(lambdas[..edge_count].iter_mut()) {
                    let w_a = panel.vertices[edge.a].inv_mass;
                    let w_b = panel.vertices[edge.b].inv_mass;
                    let alpha_tilde = edge.compliance / (dt * dt);
                    let w_sum = w_a + w_b + alpha_tilde;
                    if w_a + w_b <= EPS_WEIGHT || w_sum <= EPS_WEIGHT {
                        continue;
                    }

                    let delta = sub3(panel.vertices[edge.b].pos, panel.vertices[edge.a].pos);
                    let dist_sq = dot3(delta, delta);
                    if !dist_sq.is_finite() || dist_sq <= EPS_WEIGHT {
                        continue;
                    }
                    let dist = dist_sq.sqrt();
                    let constraint = dist - edge.rest_length;
                    let d_lambda = (-constraint - alpha_tilde * *lambda) / w_sum;
                    if !d_lambda.is_finite() {
                        continue;
                    }
                    *lambda += d_lambda;

                    let grad = scale3(delta, 1.0 / dist);
                    if w_a > 0.0 {
                        let candidate =
                            sub3(panel.vertices[edge.a].pos, scale3(grad, d_lambda * w_a));
                        if is_finite3(candidate) {
                            panel.vertices[edge.a].pos = candidate;
                        }
                    }
                    if w_b > 0.0 {
                        let candidate =
                            add3(panel.vertices[edge.b].pos, scale3(grad, d_lambda * w_b));
                        if is_finite3(candidate) {
                            panel.vertices[edge.b].pos = candidate;
                        }
                    }
                }

                // 3. Capsule SDF contact projection on movable vertices only.
                for v in &mut panel.vertices {
                    if v.inv_mass <= 0.0 {
                        continue;
                    }
                    let mut p = v.pos;
                    for capsule in capsules {
                        p = capsule.project_point(p, margin);
                    }
                    v.pos = if is_finite3(p) { p } else { v.prev_pos };
                }
            }
        }

        Ok(())
    }
}
