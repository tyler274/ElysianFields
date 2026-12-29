//! Augmented Vertex Block Descent (AVBD) implicit Euler solver.
//!
//! Implements the vertex-centric block-coordinate descent formulation of
//! **Vertex Block Descent** (Chen et al., SIGGRAPH 2024) extended with the
//! **Augmented Vertex Block Descent** dual multiplier warm-start, adaptive
//! penalty stiffness ramp, and high-stiffness conditioning of **Giles, Diaz &
//! Yuksel (SIGGRAPH 2025)**.
//!
//! Each vertex block solves a 3x3 symmetric positive-definite Newton system
//! accumulated in `f64` precision so extreme stiffness ratios (for example,
//! `1e7` inextensible straps coupled to `1e2` compliant cloth) converge cleanly
//! without floating-point cancellation, sag, or blow-up.

use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

use crate::AvbdError;
use crate::ogc::{OgcConfig, OgcObstacle};

const MIN_EDGE_LEN: f64 = 1e-9;
const MIN_HESSIAN_DIAG: f64 = 1e-12;
/// Maximum vertex count permitted by [`AvbdSolver::grid_panel`].
pub const MAX_CLOTH_GRID_VERTICES: usize = 65_536;
/// Maximum primal/dual iterations permitted per [`AvbdSolver::step`].
pub const MAX_AVBD_ITERATIONS: u32 = 256;

#[inline]
fn sanitize_nonneg_f32(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_range_f32(value: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        fallback
    }
}

/// Classification for distance constraints affecting default penalty ramping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistanceConstraintKind {
    /// Compliant garment stretch/shear edge.
    ClothStretch,
    /// Stiff strap, welt, buckle, or anchor tether.
    InextensibleStrap,
}

/// Pairwise distance constraint `C(x_a, x_b) = ||x_a - x_b|| - rest_length`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DistanceConstraint {
    /// First vertex index.
    pub a: usize,
    /// Second vertex index.
    pub b: usize,
    /// Rest separation in meters.
    pub rest_length: f32,
    /// Target stiffness coefficient (N/m equivalent).
    pub stiffness: f32,
    /// Constraint semantic classification.
    pub kind: DistanceConstraintKind,
    /// Augmented Lagrangian dual multiplier (warm-started across steps).
    pub lambda: f64,
    /// Current adaptive penalty stiffness.
    pub penalty: f64,
    /// Upper bound on absolute dual force (`f64::INFINITY` for hard equality).
    pub force_limit: f64,
}

impl DistanceConstraint {
    /// Creates a new compliant cloth stretch constraint.
    #[must_use]
    pub fn cloth_stretch(a: usize, b: usize, rest_length: f32, stiffness: f32) -> Self {
        Self::new(
            a,
            b,
            rest_length,
            stiffness,
            DistanceConstraintKind::ClothStretch,
        )
    }

    /// Creates a new high-stiffness strap/tether constraint (e.g., `1e7`).
    #[must_use]
    pub fn strap(a: usize, b: usize, rest_length: f32, stiffness: f32) -> Self {
        Self::new(
            a,
            b,
            rest_length,
            stiffness,
            DistanceConstraintKind::InextensibleStrap,
        )
    }

    /// Constructs a distance constraint with initialized dual and penalty state.
    #[must_use]
    pub fn new(
        a: usize,
        b: usize,
        rest_length: f32,
        stiffness: f32,
        kind: DistanceConstraintKind,
    ) -> Self {
        let clamped_stiffness = sanitize_nonneg_f32(stiffness);
        let init_penalty = match kind {
            DistanceConstraintKind::ClothStretch => f64::from(clamped_stiffness),
            DistanceConstraintKind::InextensibleStrap => {
                (f64::from(clamped_stiffness) * 0.25).max(1.0)
            }
        };
        Self {
            a,
            b,
            rest_length: sanitize_nonneg_f32(rest_length),
            stiffness: clamped_stiffness,
            kind,
            lambda: 0.0,
            penalty: init_penalty,
            force_limit: f64::INFINITY,
        }
    }
}

/// Dihedral bending constraint across shared hinge edge `(a, b)` with wing
/// vertices `(c, d)`.
///
/// Residual is the signed dihedral angle difference `theta - rest_angle`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DihedralBendConstraint {
    /// First hinge vertex.
    pub a: usize,
    /// Second hinge vertex.
    pub b: usize,
    /// First wing vertex forming triangle `(a, b, c)`.
    pub c: usize,
    /// Second wing vertex forming triangle `(b, a, d)`.
    pub d: usize,
    /// Rest dihedral angle in radians.
    pub rest_angle: f32,
    /// Target bending stiffness.
    pub stiffness: f32,
    /// Augmented Lagrangian dual multiplier.
    pub lambda: f64,
    /// Current adaptive penalty stiffness.
    pub penalty: f64,
}

impl DihedralBendConstraint {
    /// Constructs a dihedral bending constraint across triangles `(a, b, c)` and `(b, a, d)`.
    #[must_use]
    pub fn new(a: usize, b: usize, c: usize, d: usize, rest_angle: f32, stiffness: f32) -> Self {
        let clamped = sanitize_nonneg_f32(stiffness);
        let safe_angle = if rest_angle.is_finite() {
            rest_angle
        } else {
            0.0
        };
        Self {
            a,
            b,
            c,
            d,
            rest_angle: safe_angle,
            stiffness: clamped,
            lambda: 0.0,
            penalty: f64::from(clamped),
        }
    }
}

/// Hard or compliant positional anchor constraint `C(x) = x - target`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PinConstraint {
    /// Constrained vertex index.
    pub vertex: usize,
    /// Target world-space position.
    pub target: Vec3,
    /// Target penalty stiffness (used when `hard == false` or as soft AL target).
    pub stiffness: f32,
    /// If `true`, enforces the pin directly via infinite-mass locking and exact placement.
    pub hard: bool,
    /// Vector dual multiplier for soft/AL pins.
    pub lambda: [f64; 3],
    /// Current adaptive penalty stiffness.
    pub penalty: f64,
}

impl PinConstraint {
    /// Creates an exact hard pin locking `vertex` to `target`.
    #[must_use]
    pub fn hard_pin(vertex: usize, target: Vec3) -> Self {
        Self {
            vertex,
            target,
            stiffness: 1.0e8,
            hard: true,
            lambda: [0.0; 3],
            penalty: 1.0e8,
        }
    }

    /// Creates an augmented Lagrangian compliant/ultra-stiff anchor pin.
    #[must_use]
    pub fn al_pin(vertex: usize, target: Vec3, stiffness: f32) -> Self {
        let clamped = sanitize_nonneg_f32(stiffness);
        Self {
            vertex,
            target,
            stiffness: clamped,
            hard: false,
            lambda: [0.0; 3],
            penalty: (f64::from(clamped) * 0.5).max(1.0),
        }
    }
}

/// Solver parameters controlling AVBD iterations, warm-starting, and damping.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AvbdParams {
    /// Number of primal+dual AVBD iterations per fixed step.
    pub iterations: u32,
    /// Warm-start decay factor `gamma` in `(0, 1]` applied to dual multipliers and penalties.
    pub warm_start_gamma: f32,
    /// Adaptive penalty ramp factor `beta` for stiff/inextensible constraints.
    pub penalty_ramp_beta: f32,
    /// Minimum penalty stiffness retained after warm-start decay.
    pub min_penalty: f32,
    /// Linear velocity damping rate (1/s).
    pub velocity_damping: f32,
    /// Uniform gravitational acceleration (m/s^2).
    pub gravity: Vec3,
    /// Weight used for OGC contact barrier penalty inside the vertex solve.
    pub contact_stiffness: f32,
    /// Maximum single-iteration Newton step displacement per vertex (meters).
    pub max_newton_step: f32,
}

impl Default for AvbdParams {
    fn default() -> Self {
        Self {
            iterations: 8,
            warm_start_gamma: 0.99,
            penalty_ramp_beta: 1.5e6,
            min_penalty: 1.0,
            velocity_damping: 0.5,
            gravity: Vec3::new(0.0, -9.81, 0.0),
            contact_stiffness: 1.0e5,
            max_newton_step: 0.25,
        }
    }
}

/// Deterministic greedy graph coloring for conflict-free parallel vertex updates.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GraphColoring {
    /// Color index assigned to each vertex (`0..color_count`).
    pub vertex_colors: Vec<u32>,
    /// Vertex lists grouped by color for deterministic parallel/GPU sweeps.
    pub buckets: Vec<Vec<usize>>,
}

impl GraphColoring {
    /// Number of distinct colors required for conflict-free sweeps.
    #[must_use]
    pub fn color_count(&self) -> usize {
        self.buckets.len()
    }

    /// Computes a deterministic greedy coloring where vertices sharing any
    /// distance or dihedral constraint never share the same color.
    #[must_use]
    pub fn build(
        vertex_count: usize,
        distance: &[DistanceConstraint],
        dihedral: &[DihedralBendConstraint],
    ) -> Self {
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); vertex_count];
        let add_edge = |adj: &mut [Vec<usize>], u: usize, v: usize| {
            if u != v && u < adj.len() && v < adj.len() {
                adj[u].push(v);
                adj[v].push(u);
            }
        };

        for c in distance {
            add_edge(&mut adj, c.a, c.b);
        }
        for c in dihedral {
            let verts = [c.a, c.b, c.c, c.d];
            for i in 0..4 {
                for j in (i + 1)..4 {
                    add_edge(&mut adj, verts[i], verts[j]);
                }
            }
        }
        for list in &mut adj {
            list.sort_unstable();
            list.dedup();
        }

        let mut vertex_colors = vec![u32::MAX; vertex_count];
        let mut used_colors: Vec<u32> = Vec::new();
        let mut max_color: usize = 0;

        for v in 0..vertex_count {
            used_colors.clear();
            for &nb in &adj[v] {
                let c = vertex_colors[nb];
                if c != u32::MAX {
                    used_colors.push(c);
                }
            }
            used_colors.sort_unstable();
            used_colors.dedup();

            let mut chosen: u32 = 0;
            for &c in &used_colors {
                if c == chosen {
                    chosen += 1;
                } else if c > chosen {
                    break;
                }
            }
            vertex_colors[v] = chosen;
            max_color = max_color.max(chosen as usize + 1);
        }

        let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); max_color];
        for (v, &c) in vertex_colors.iter().enumerate() {
            buckets[c as usize].push(v);
        }

        Self {
            vertex_colors,
            buckets,
        }
    }

    /// Verifies that no constraint couples two vertices sharing the same color.
    #[must_use]
    pub fn is_valid(
        &self,
        distance: &[DistanceConstraint],
        dihedral: &[DihedralBendConstraint],
    ) -> bool {
        for c in distance {
            if c.a != c.b && self.vertex_colors.get(c.a) == self.vertex_colors.get(c.b) {
                return false;
            }
        }
        for c in dihedral {
            let verts = [c.a, c.b, c.c, c.d];
            for i in 0..4 {
                for j in (i + 1)..4 {
                    if verts[i] != verts[j]
                        && self.vertex_colors.get(verts[i]) == self.vertex_colors.get(verts[j])
                    {
                        return false;
                    }
                }
            }
        }
        true
    }
}

/// Telemetry returned by [`AvbdSolver::step`].
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AvbdStepStats {
    /// Iterations executed.
    pub iterations: u32,
    /// Number of graph colors swept per iteration.
    pub color_count: usize,
    /// Maximum absolute stretch error across all distance constraints (meters).
    pub max_stretch_error: f32,
    /// Maximum relative stretch ratio error `|len - rest| / rest`.
    pub max_relative_stretch: f32,
    /// Maximum absolute dihedral angle error (radians).
    pub max_bend_error: f32,
    /// Maximum positional error on hard/AL pin constraints (meters).
    pub max_pin_error: f32,
    /// Highest active penalty stiffness across all constraints.
    pub max_active_penalty: f64,
    /// True if all output positions and velocities are finite.
    pub all_finite: bool,
}

/// Vertex-centric Augmented Vertex Block Descent solver.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvbdSolver {
    /// Current vertex positions (world space, meters).
    pub positions: Vec<Vec3>,
    /// Positions at the start of the current step.
    pub prev_positions: Vec<Vec3>,
    /// Linear velocities (m/s).
    pub velocities: Vec<Vec3>,
    /// Per-vertex masses (kg; `0.0` indicates static/pinned).
    pub masses: Vec<f32>,
    /// External per-vertex forces (N) cleared by caller when transient.
    pub external_forces: Vec<Vec3>,
    /// Distance/stretch/strap constraints.
    pub distance_constraints: Vec<DistanceConstraint>,
    /// Dihedral bending constraints.
    pub dihedral_constraints: Vec<DihedralBendConstraint>,
    /// Positional pin/anchor constraints.
    pub pin_constraints: Vec<PinConstraint>,
    /// Solver hyperparameters.
    pub params: AvbdParams,
    /// Cached deterministic graph coloring.
    pub coloring: GraphColoring,
    /// Incidence list: distance constraints per vertex.
    distance_incident: Vec<Vec<usize>>,
    /// Incidence list: dihedral constraints per vertex `(constraint_idx, local_slot 0..4)`.
    dihedral_incident: Vec<Vec<(usize, u8)>>,
    /// Incidence list: pin constraints per vertex.
    pin_incident: Vec<Vec<usize>>,
    /// Cached hard-pin mask for O(1) lookups during solves.
    hard_pinned: Vec<bool>,
    /// Monotonic step counter.
    pub step_count: u64,
}

/// Parameters describing a rectangular cloth grid panel built by [`AvbdSolver::grid_panel`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClothPanelSpec {
    /// Number of columns (must be at least 2).
    pub cols: usize,
    /// Number of rows (must be at least 2).
    pub rows: usize,
    /// Rest edge spacing in meters.
    pub spacing: f32,
    /// Top-left world-space origin.
    pub origin: Vec3,
    /// Uniform mass per vertex (kg).
    pub vertex_mass: f32,
    /// Structural stretch stiffness.
    pub stretch_stiffness: f32,
    /// Dihedral bending stiffness.
    pub bend_stiffness: f32,
}

impl AvbdSolver {
    /// Constructs a new solver from initial vertex positions and uniform mass per vertex.
    ///
    /// # Errors
    /// Returns [`AvbdError::InvalidParameter`] if `vertex_mass` is negative or non-finite.
    pub fn new(
        positions: Vec<Vec3>,
        vertex_mass: f32,
        params: AvbdParams,
    ) -> Result<Self, AvbdError> {
        if !vertex_mass.is_finite() || vertex_mass < 0.0 {
            return Err(AvbdError::InvalidParameter {
                name: "vertex_mass",
                reason: "must be finite and non-negative".to_owned(),
            });
        }
        let n = positions.len();
        let solver = Self {
            prev_positions: positions.clone(),
            velocities: vec![Vec3::ZERO; n],
            masses: vec![vertex_mass; n],
            external_forces: vec![Vec3::ZERO; n],
            positions,
            distance_constraints: Vec::new(),
            dihedral_constraints: Vec::new(),
            pin_constraints: Vec::new(),
            params,
            coloring: GraphColoring::default(),
            distance_incident: vec![Vec::new(); n],
            dihedral_incident: vec![Vec::new(); n],
            pin_incident: vec![Vec::new(); n],
            hard_pinned: vec![false; n],
            step_count: 0,
        };
        Ok(solver)
    }

    /// Builds a rectangular cloth grid panel in the XY plane (hanging along `-Y`).
    ///
    /// Returns `(solver, triangle_indices)`.
    ///
    /// # Errors
    /// Returns [`AvbdError::InvalidParameter`] if dimensions or mass are invalid.
    pub fn grid_panel(
        spec: ClothPanelSpec,
        params: AvbdParams,
    ) -> Result<(Self, Vec<[usize; 3]>), AvbdError> {
        let ClothPanelSpec {
            cols,
            rows,
            spacing,
            origin,
            vertex_mass,
            stretch_stiffness,
            bend_stiffness,
        } = spec;
        if cols < 2 || rows < 2 {
            return Err(AvbdError::InvalidParameter {
                name: "cols/rows",
                reason: "must each be at least 2".to_owned(),
            });
        }
        let vertex_count = cols
            .checked_mul(rows)
            .ok_or_else(|| AvbdError::InvalidParameter {
                name: "cols/rows",
                reason: "vertex count overflows usize".to_owned(),
            })?;
        if vertex_count > MAX_CLOTH_GRID_VERTICES {
            return Err(AvbdError::InvalidParameter {
                name: "cols/rows",
                reason: format!(
                    "vertex count {vertex_count} exceeds cap {MAX_CLOTH_GRID_VERTICES}"
                ),
            });
        }
        if !spacing.is_finite() || spacing <= 0.0 {
            return Err(AvbdError::InvalidParameter {
                name: "spacing",
                reason: "must be finite and positive".to_owned(),
            });
        }
        if !stretch_stiffness.is_finite() || stretch_stiffness < 0.0 {
            return Err(AvbdError::InvalidParameter {
                name: "stretch_stiffness",
                reason: "must be finite and non-negative".to_owned(),
            });
        }
        if !bend_stiffness.is_finite() || bend_stiffness < 0.0 {
            return Err(AvbdError::InvalidParameter {
                name: "bend_stiffness",
                reason: "must be finite and non-negative".to_owned(),
            });
        }

        let mut positions = Vec::with_capacity(vertex_count);
        for r in 0..rows {
            for c in 0..cols {
                positions.push(origin + Vec3::new(c as f32 * spacing, -(r as f32) * spacing, 0.0));
            }
        }

        let mut solver = Self::new(positions, vertex_mass, params)?;
        let idx = |c: usize, r: usize| r * cols + c;

        // Structural edges.
        for r in 0..rows {
            for c in 0..cols {
                if c + 1 < cols {
                    solver
                        .distance_constraints
                        .push(DistanceConstraint::cloth_stretch(
                            idx(c, r),
                            idx(c + 1, r),
                            spacing,
                            stretch_stiffness,
                        ));
                }
                if r + 1 < rows {
                    solver
                        .distance_constraints
                        .push(DistanceConstraint::cloth_stretch(
                            idx(c, r),
                            idx(c, r + 1),
                            spacing,
                            stretch_stiffness,
                        ));
                }
            }
        }

        // Triangles + diagonal shear + dihedral bend hinges.
        let mut triangles = Vec::with_capacity((cols - 1) * (rows - 1) * 2);
        let diag_len = spacing * std::f32::consts::SQRT_2;
        for r in 0..(rows - 1) {
            for c in 0..(cols - 1) {
                let p00 = idx(c, r);
                let p10 = idx(c + 1, r);
                let p01 = idx(c, r + 1);
                let p11 = idx(c + 1, r + 1);
                triangles.push([p00, p10, p11]);
                triangles.push([p00, p11, p01]);

                solver
                    .distance_constraints
                    .push(DistanceConstraint::cloth_stretch(
                        p00,
                        p11,
                        diag_len,
                        stretch_stiffness * 0.5,
                    ));

                if bend_stiffness > 0.0 {
                    solver
                        .dihedral_constraints
                        .push(DihedralBendConstraint::new(
                            p00,
                            p11,
                            p10,
                            p01,
                            0.0,
                            bend_stiffness,
                        ));
                }
            }
        }

        solver.rebuild_topology()?;
        Ok((solver, triangles))
    }

    /// Adds a distance constraint without immediately rebuilding topology.
    pub fn push_distance_constraint(&mut self, constraint: DistanceConstraint) {
        self.distance_constraints.push(constraint);
    }

    /// Adds a dihedral bending constraint without immediately rebuilding topology.
    pub fn push_dihedral_constraint(&mut self, constraint: DihedralBendConstraint) {
        self.dihedral_constraints.push(constraint);
    }

    /// Adds a pin constraint without immediately rebuilding topology.
    pub fn push_pin_constraint(&mut self, constraint: PinConstraint) {
        self.pin_constraints.push(constraint);
    }

    /// Validates all constraints, rebuilds vertex incidence lists, and computes
    /// a fresh deterministic [`GraphColoring`].
    ///
    /// # Errors
    /// Returns [`AvbdError::VertexIndexOutOfBounds`] if any constraint references
    /// an invalid vertex index.
    pub fn rebuild_topology(&mut self) -> Result<(), AvbdError> {
        let n = self.positions.len();
        let check = |index: usize| {
            if index >= n {
                Err(AvbdError::VertexIndexOutOfBounds {
                    index,
                    vertex_count: n,
                })
            } else {
                Ok(())
            }
        };

        self.distance_incident = vec![Vec::new(); n];
        self.dihedral_incident = vec![Vec::new(); n];
        self.pin_incident = vec![Vec::new(); n];
        self.hard_pinned = vec![false; n];

        for (i, c) in self.distance_constraints.iter().enumerate() {
            check(c.a)?;
            check(c.b)?;
            self.distance_incident[c.a].push(i);
            if c.b != c.a {
                self.distance_incident[c.b].push(i);
            }
        }

        for (i, c) in self.dihedral_constraints.iter().enumerate() {
            check(c.a)?;
            check(c.b)?;
            check(c.c)?;
            check(c.d)?;
            self.dihedral_incident[c.a].push((i, 0));
            self.dihedral_incident[c.b].push((i, 1));
            self.dihedral_incident[c.c].push((i, 2));
            self.dihedral_incident[c.d].push((i, 3));
        }

        for (i, c) in self.pin_constraints.iter().enumerate() {
            check(c.vertex)?;
            self.pin_incident[c.vertex].push(i);
            if c.hard {
                self.hard_pinned[c.vertex] = true;
            }
        }

        self.coloring =
            GraphColoring::build(n, &self.distance_constraints, &self.dihedral_constraints);
        Ok(())
    }

    /// Steps the AVBD solver forward by `dt` seconds with optional OGC obstacles
    /// contributing orthogonal contact forces directly inside each vertex block.
    pub fn step(
        &mut self,
        dt: f32,
        obstacles: &[OgcObstacle],
        ogc_config: Option<&OgcConfig>,
    ) -> AvbdStepStats {
        if !dt.is_finite() || dt <= 0.0 || self.positions.is_empty() {
            return AvbdStepStats {
                all_finite: self.positions.iter().all(|p| p.is_finite()),
                color_count: self.coloring.color_count(),
                ..AvbdStepStats::default()
            };
        }

        if self.coloring.vertex_colors.len() != self.positions.len() {
            let _ = self.rebuild_topology();
        }

        let n = self.positions.len();
        let dt = dt.clamp(1.0e-5, 0.25);
        let h = f64::from(dt);
        let h2 = h * h;
        let inv_h2 = 1.0 / h2;
        let gamma = f64::from(sanitize_range_f32(
            self.params.warm_start_gamma,
            0.0,
            1.0,
            0.99,
        ));
        let min_penalty = f64::from(sanitize_range_f32(
            self.params.min_penalty,
            0.0,
            1.0e12,
            1.0,
        ));
        let beta = f64::from(sanitize_range_f32(
            self.params.penalty_ramp_beta,
            0.0,
            1.0e12,
            0.0,
        ));
        let contact_k = f64::from(sanitize_range_f32(
            self.params.contact_stiffness,
            0.0,
            1.0e12,
            0.0,
        ));
        let max_step = f64::from(sanitize_range_f32(
            self.params.max_newton_step,
            1.0e-5,
            10.0,
            0.25,
        ));

        // 1. Snapshot previous positions & compute inertial targets y_i.
        self.prev_positions.copy_from_slice(&self.positions);
        let mut inertial = vec![[0.0_f64; 3]; n];
        for (i, target) in inertial.iter_mut().enumerate().take(n) {
            let p = self.prev_positions[i];
            let v = self.velocities[i];
            let m = f64::from(sanitize_nonneg_f32(self.masses[i]));
            let f_ext = if self.external_forces[i].is_finite() {
                self.external_forces[i]
            } else {
                Vec3::ZERO
            };
            let gravity = if self.params.gravity.is_finite() {
                self.params.gravity
            } else {
                Vec3::ZERO
            };
            let a = if m > 0.0 {
                gravity + f_ext / (m as f32)
            } else {
                Vec3::ZERO
            };
            let cand_target = [
                f64::from(p.x) + h * f64::from(v.x) + h2 * f64::from(a.x),
                f64::from(p.y) + h * f64::from(v.y) + h2 * f64::from(a.y),
                f64::from(p.z) + h * f64::from(v.z) + h2 * f64::from(a.z),
            ];
            *target = if cand_target[0].is_finite()
                && cand_target[1].is_finite()
                && cand_target[2].is_finite()
            {
                cand_target
            } else {
                [f64::from(p.x), f64::from(p.y), f64::from(p.z)]
            };
            if self.hard_pinned[i] {
                if let Some(&pin_idx) = self.pin_incident[i]
                    .iter()
                    .find(|&&pi| self.pin_constraints[pi].hard)
                {
                    self.positions[i] = self.pin_constraints[pin_idx].target;
                    self.velocities[i] = Vec3::ZERO;
                }
            } else if m > 0.0 {
                // Warm-start vertex prediction along inertial target.
                let pred = Vec3::new(target[0] as f32, target[1] as f32, target[2] as f32);
                if pred.is_finite() {
                    self.positions[i] = pred;
                }
            }
        }

        // 2. Warm-start dual multipliers and penalty stiffnesses (AVBD).
        for c in &mut self.distance_constraints {
            c.lambda *= gamma;
            let k_target = f64::from(c.stiffness);
            let k_floor = match c.kind {
                DistanceConstraintKind::ClothStretch => min_penalty.min(k_target),
                DistanceConstraintKind::InextensibleStrap => {
                    (k_target * 0.25).max(min_penalty).min(k_target)
                }
            };
            c.penalty = (c.penalty * gamma).clamp(k_floor, k_target);
        }
        for c in &mut self.dihedral_constraints {
            c.lambda *= gamma;
            let k_target = f64::from(c.stiffness);
            c.penalty = (c.penalty * gamma).clamp(min_penalty.min(k_target), k_target);
        }
        for c in &mut self.pin_constraints {
            if !c.hard {
                for comp in &mut c.lambda {
                    *comp *= gamma;
                }
                let k_target = f64::from(c.stiffness);
                c.penalty = (c.penalty * gamma).clamp(min_penalty.min(k_target), k_target);
            }
        }

        // Compute working copy in f64 for extreme stiffness ratio conditioning.
        let mut x_f64: Vec<[f64; 3]> = self
            .positions
            .iter()
            .map(|p| [f64::from(p.x), f64::from(p.y), f64::from(p.z)])
            .collect();

        // 3. Primal colored block-coordinate descent sweeps, followed by the
        //    outer augmented Lagrangian dual multiplier & penalty ramp update
        //    (prevents dual over-integration on extreme stiffness ratios such as 1e7).
        let iterations = self.params.iterations.clamp(1, MAX_AVBD_ITERATIONS);
        for _iter in 0..iterations {
            for bucket in &self.coloring.buckets {
                for &vi in bucket {
                    if self.hard_pinned[vi] || self.masses[vi] <= 0.0 {
                        continue;
                    }
                    let xi = x_f64[vi];
                    let yi = inertial[vi];
                    let mi_inv_h2 = f64::from(self.masses[vi]) * inv_h2;

                    let mut g = [
                        mi_inv_h2 * (xi[0] - yi[0]),
                        mi_inv_h2 * (xi[1] - yi[1]),
                        mi_inv_h2 * (xi[2] - yi[2]),
                    ];
                    let mut h_mat = [
                        [mi_inv_h2, 0.0, 0.0],
                        [0.0, mi_inv_h2, 0.0],
                        [0.0, 0.0, mi_inv_h2],
                    ];

                    // Distance / strap constraints.
                    for &ci in &self.distance_incident[vi] {
                        let c = &self.distance_constraints[ci];
                        if c.a == c.b {
                            continue;
                        }
                        let (other, sign) = if c.a == vi { (c.b, 1.0) } else { (c.a, -1.0) };
                        let xo = x_f64[other];
                        let dx = [xi[0] - xo[0], xi[1] - xo[1], xi[2] - xo[2]];
                        let len = vec_len(dx);
                        let dir = if len > MIN_EDGE_LEN {
                            [dx[0] / len, dx[1] / len, dx[2] / len]
                        } else {
                            // Deterministic fallback axis for coincident vertices.
                            [0.0, sign, 0.0]
                        };
                        let rest = f64::from(c.rest_length);
                        let residual = len - rest;
                        let force =
                            (c.penalty * residual + c.lambda).clamp(-c.force_limit, c.force_limit);

                        // Gradient contribution: f * dir
                        g[0] += force * dir[0];
                        g[1] += force * dir[1];
                        g[2] += force * dir[2];

                        // Gauss-Newton Hessian: k * dir * dir^T
                        add_outer_product(&mut h_mat, c.penalty, dir);

                        // PSD-clamped geometric Hessian when under tension (force > 0).
                        if force > 0.0 && len > MIN_EDGE_LEN {
                            let geo = force / len;
                            for r in 0..3 {
                                for col in 0..3 {
                                    let proj = if r == col { 1.0 } else { 0.0 } - dir[r] * dir[col];
                                    h_mat[r][col] += geo * proj;
                                }
                            }
                        }
                    }

                    // Dihedral bending constraints.
                    for &(ci, slot) in &self.dihedral_incident[vi] {
                        let c = &self.dihedral_constraints[ci];
                        if let Some((angle, grads)) = compute_dihedral_angle_and_grads(
                            x_f64[c.a], x_f64[c.b], x_f64[c.c], x_f64[c.d],
                        ) {
                            let residual = wrap_angle(angle - f64::from(c.rest_angle));
                            let force = c.penalty * residual + c.lambda;
                            let grad = grads[slot as usize];
                            g[0] += force * grad[0];
                            g[1] += force * grad[1];
                            g[2] += force * grad[2];
                            add_outer_product(&mut h_mat, c.penalty, grad);
                        }
                    }

                    // Soft / AL pin constraints.
                    for &pi in &self.pin_incident[vi] {
                        let p = &self.pin_constraints[pi];
                        if p.hard {
                            continue;
                        }
                        let t = [
                            f64::from(p.target.x),
                            f64::from(p.target.y),
                            f64::from(p.target.z),
                        ];
                        for axis in 0..3 {
                            let res = xi[axis] - t[axis];
                            g[axis] += p.penalty * res + p.lambda[axis];
                            h_mat[axis][axis] += p.penalty;
                        }
                    }

                    // Orthogonal OGC obstacle barrier contribution.
                    if let Some(cfg) = ogc_config {
                        let p_vec = Vec3::new(xi[0] as f32, xi[1] as f32, xi[2] as f32);
                        for obs in obstacles {
                            if let Some(contact) = obs.query_point(p_vec, cfg.default_offset)
                                && contact.signed_distance < 0.0
                            {
                                let nrm = [
                                    f64::from(contact.normal.x),
                                    f64::from(contact.normal.y),
                                    f64::from(contact.normal.z),
                                ];
                                let pen = f64::from(contact.signed_distance); // negative
                                let eff_k =
                                    contact_k * f64::from(sanitize_nonneg_f32(cfg.barrier_weight));
                                let f_n = eff_k * pen; // negative along n -> pushes outward
                                g[0] += f_n * nrm[0];
                                g[1] += f_n * nrm[1];
                                g[2] += f_n * nrm[2];
                                add_outer_product(&mut h_mat, eff_k, nrm);
                            }
                        }
                    }

                    // Solve 3x3 SPD Newton system: H * dx = -g.
                    let rhs = [-g[0], -g[1], -g[2]];
                    if let Some(mut delta) = solve_3x3_spd(h_mat, rhs) {
                        let d_len = vec_len(delta);
                        if d_len.is_finite() {
                            if d_len > max_step {
                                let s = max_step / d_len;
                                delta = [delta[0] * s, delta[1] * s, delta[2] * s];
                            }
                            x_f64[vi] = [xi[0] + delta[0], xi[1] + delta[1], xi[2] + delta[2]];
                        }
                    }
                }
            }
        }

        // Outer dual multiplier & adaptive penalty ramp update (AVBD).
        // Use a conservative dual step size rho <= penalty for inexact primal sweeps
        // so extreme stiffness ratios (e.g., 1e7) cannot pump excess dual energy.
        let dual_step_cap = 1.0e3_f64;
        for c in &mut self.distance_constraints {
            let d = sub(x_f64[c.a], x_f64[c.b]);
            let residual = vec_len(d) - f64::from(c.rest_length);
            if residual.is_finite() {
                let rho = (0.25 * c.penalty).min(dual_step_cap);
                c.lambda = (rho * residual + c.lambda).clamp(-c.force_limit, c.force_limit);
                let k_target = f64::from(c.stiffness);
                let ramp = match c.kind {
                    DistanceConstraintKind::ClothStretch => beta * 0.1 * residual.abs(),
                    DistanceConstraintKind::InextensibleStrap => beta * residual.abs().max(1e-3),
                };
                c.penalty = (c.penalty + ramp).min(k_target);
            }
        }
        let dihedral_dual_cap = 2.0_f64;
        for c in &mut self.dihedral_constraints {
            if let Some((angle, _)) =
                compute_dihedral_angle_and_grads(x_f64[c.a], x_f64[c.b], x_f64[c.c], x_f64[c.d])
            {
                let residual = wrap_angle(angle - f64::from(c.rest_angle));
                if residual.is_finite() {
                    let rho = (0.5 * c.penalty).min(dihedral_dual_cap);
                    let max_torque = f64::from(c.stiffness) * std::f64::consts::PI;
                    c.lambda = (c.lambda + rho * residual).clamp(-max_torque, max_torque);
                    let k_target = f64::from(c.stiffness);
                    c.penalty = (c.penalty + beta * 0.05 * residual.abs()).min(k_target);
                }
            }
        }
        for p in &mut self.pin_constraints {
            if !p.hard {
                let xi = x_f64[p.vertex];
                let t = [
                    f64::from(p.target.x),
                    f64::from(p.target.y),
                    f64::from(p.target.z),
                ];
                let rho = (0.5 * p.penalty).min(dual_step_cap);
                let mut norm_sq = 0.0;
                for axis in 0..3 {
                    let res = xi[axis] - t[axis];
                    p.lambda[axis] += rho * res;
                    norm_sq += res * res;
                }
                let k_target = f64::from(p.stiffness);
                p.penalty = (p.penalty + beta * norm_sq.sqrt().max(1e-3)).min(k_target);
            }
        }

        // Write back positions & enforce hard pins explicitly.
        for (i, pos_f64) in x_f64.iter().enumerate().take(n) {
            if self.hard_pinned[i] {
                if let Some(&pin_idx) = self.pin_incident[i]
                    .iter()
                    .find(|&&pi| self.pin_constraints[pi].hard)
                {
                    self.positions[i] = self.pin_constraints[pin_idx].target;
                }
            } else {
                let candidate = Vec3::new(pos_f64[0] as f32, pos_f64[1] as f32, pos_f64[2] as f32);
                if candidate.is_finite() {
                    self.positions[i] = candidate;
                } else if self.prev_positions[i].is_finite() {
                    self.positions[i] = self.prev_positions[i];
                } else {
                    self.positions[i] = Vec3::ZERO;
                }
            }
        }

        // 4. Implicit velocity update with exponential damping.
        let damp = (-sanitize_range_f32(self.params.velocity_damping, 0.0, 100.0, 0.5) * dt).exp();
        for i in 0..n {
            if self.hard_pinned[i] || self.masses[i] <= 0.0 {
                self.velocities[i] = Vec3::ZERO;
            } else {
                let v = ((self.positions[i] - self.prev_positions[i]) / dt) * damp;
                self.velocities[i] = if v.is_finite() { v } else { Vec3::ZERO };
            }
        }

        self.step_count += 1;
        self.compute_stats(iterations)
    }

    /// Re-synchronizes velocities after an external projection (e.g., OGC offset pass).
    pub fn sync_velocities_after_projection(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let damp = (-sanitize_range_f32(self.params.velocity_damping, 0.0, 100.0, 0.5) * dt).exp();
        for i in 0..self.positions.len() {
            if self.hard_pinned[i] || self.masses[i] <= 0.0 {
                self.velocities[i] = Vec3::ZERO;
            } else {
                let v = ((self.positions[i] - self.prev_positions[i]) / dt) * damp;
                self.velocities[i] = if v.is_finite() { v } else { Vec3::ZERO };
            }
        }
    }

    /// Returns whether vertex `index` is locked by a hard pin.
    #[must_use]
    pub fn is_hard_pinned(&self, index: usize) -> bool {
        self.hard_pinned.get(index).copied().unwrap_or(false)
    }

    /// Returns a slice of the hard-pin flags for OGC projection masking.
    #[must_use]
    pub fn hard_pinned_mask(&self) -> &[bool] {
        &self.hard_pinned
    }

    fn compute_stats(&self, iterations: u32) -> AvbdStepStats {
        let mut max_stretch_error: f32 = 0.0;
        let mut max_relative_stretch: f32 = 0.0;
        let mut max_bend_error: f32 = 0.0;
        let mut max_pin_error: f32 = 0.0;
        let mut max_active_penalty: f64 = 0.0;

        for c in &self.distance_constraints {
            let len = self.positions[c.a].distance(self.positions[c.b]);
            let err = (len - c.rest_length).abs();
            max_stretch_error = max_stretch_error.max(err);
            if c.rest_length > 1e-6 {
                max_relative_stretch = max_relative_stretch.max(err / c.rest_length);
            }
            max_active_penalty = max_active_penalty.max(c.penalty);
        }

        for c in &self.dihedral_constraints {
            let a = to_f64(self.positions[c.a]);
            let b = to_f64(self.positions[c.b]);
            let cv = to_f64(self.positions[c.c]);
            let d = to_f64(self.positions[c.d]);
            if let Some((angle, _)) = compute_dihedral_angle_and_grads(a, b, cv, d) {
                let err = wrap_angle(angle - f64::from(c.rest_angle)).abs() as f32;
                max_bend_error = max_bend_error.max(err);
            }
            max_active_penalty = max_active_penalty.max(c.penalty);
        }

        for p in &self.pin_constraints {
            let err = self.positions[p.vertex].distance(p.target);
            max_pin_error = max_pin_error.max(err);
            max_active_penalty = max_active_penalty.max(p.penalty);
        }

        let all_finite = self.positions.iter().all(|p| p.is_finite())
            && self.velocities.iter().all(|v| v.is_finite());

        AvbdStepStats {
            iterations,
            color_count: self.coloring.color_count(),
            max_stretch_error,
            max_relative_stretch,
            max_bend_error,
            max_pin_error,
            max_active_penalty,
            all_finite,
        }
    }
}

#[inline]
fn to_f64(v: Vec3) -> [f64; 3] {
    [f64::from(v.x), f64::from(v.y), f64::from(v.z)]
}

#[inline]
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn vec_len(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

#[inline]
fn add_outer_product(h: &mut [[f64; 3]; 3], scale: f64, g: [f64; 3]) {
    if scale <= 0.0 {
        return;
    }
    for r in 0..3 {
        for c in 0..3 {
            h[r][c] += scale * g[r] * g[c];
        }
    }
}

#[inline]
fn wrap_angle(angle: f64) -> f64 {
    if !angle.is_finite() {
        return 0.0;
    }
    let pi = std::f64::consts::PI;
    let two_pi = std::f64::consts::TAU;
    let mut a = (angle + pi) % two_pi;
    if a < 0.0 {
        a += two_pi;
    }
    a - pi
}

/// Computes signed dihedral angle and vertex gradients `(a, b, c, d)` for
/// adjacent triangles `(a, b, c)` and `(b, a, d)` sharing hinge edge `(a, b)`.
fn compute_dihedral_angle_and_grads(
    a: [f64; 3],
    b: [f64; 3],
    c: [f64; 3],
    d: [f64; 3],
) -> Option<(f64, [[f64; 3]; 4])> {
    let e = sub(b, a);
    let e_len = vec_len(e);
    if e_len < MIN_EDGE_LEN {
        return None;
    }
    let e_hat = [e[0] / e_len, e[1] / e_len, e[2] / e_len];

    let e_ac = sub(c, a);
    let e_ad = sub(d, a);
    let e_bc = sub(c, b);
    let e_bd = sub(d, b);

    let n1 = cross(e, e_ac);
    let n2 = cross(e_ad, e);
    let n1_sq = dot(n1, n1);
    let n2_sq = dot(n2, n2);
    if n1_sq < 1e-18 || n2_sq < 1e-18 {
        return None;
    }
    let n1_len = n1_sq.sqrt();
    let n2_len = n2_sq.sqrt();
    let n1_hat = [n1[0] / n1_len, n1[1] / n1_len, n1[2] / n1_len];
    let n2_hat = [n2[0] / n2_len, n2[1] / n2_len, n2[2] / n2_len];

    let sin_theta = dot(e_hat, cross(n1_hat, n2_hat));
    let cos_theta = dot(n1_hat, n2_hat).clamp(-1.0, 1.0);
    let theta = sin_theta.atan2(cos_theta);

    // Classic Bridson/Grinspun hinge-bending analytic gradients matching the
    // right-handed sign convention `sin_theta = e_hat . (n1_hat x n2_hat)`.
    let grad_c = [
        -e_len * n1[0] / n1_sq,
        -e_len * n1[1] / n1_sq,
        -e_len * n1[2] / n1_sq,
    ];
    let grad_d = [
        -e_len * n2[0] / n2_sq,
        -e_len * n2[1] / n2_sq,
        -e_len * n2[2] / n2_sq,
    ];

    let inv_e_len = 1.0 / e_len;
    let alpha_c = dot(e_ac, e_hat) * inv_e_len;
    let alpha_d = dot(e_ad, e_hat) * inv_e_len;
    let beta_c = -dot(e_bc, e_hat) * inv_e_len;
    let beta_d = -dot(e_bd, e_hat) * inv_e_len;

    let grad_a = [
        -beta_c * grad_c[0] - beta_d * grad_d[0],
        -beta_c * grad_c[1] - beta_d * grad_d[1],
        -beta_c * grad_c[2] - beta_d * grad_d[2],
    ];
    let grad_b = [
        -alpha_c * grad_c[0] - alpha_d * grad_d[0],
        -alpha_c * grad_c[1] - alpha_d * grad_d[1],
        -alpha_c * grad_c[2] - alpha_d * grad_d[2],
    ];

    Some((theta, [grad_a, grad_b, grad_c, grad_d]))
}

/// Solves a 3x3 symmetric positive-definite linear system `A x = b` via
/// Cholesky-guarded Cramer's rule in `f64`.
fn solve_3x3_spd(mut a: [[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    // Ensure tiny regularization floor on diagonal for singular corners.
    for (i, row) in a.iter_mut().enumerate() {
        if row[i] < MIN_HESSIAN_DIAG {
            row[i] = MIN_HESSIAN_DIAG;
        }
    }

    let c00 = a[1][1] * a[2][2] - a[1][2] * a[2][1];
    let c01 = a[1][2] * a[2][0] - a[1][0] * a[2][2];
    let c02 = a[1][0] * a[2][1] - a[1][1] * a[2][0];
    let det = a[0][0] * c00 + a[0][1] * c01 + a[0][2] * c02;
    if !det.is_finite() || det.abs() < 1e-24 {
        return None;
    }

    let c11 = a[0][0] * a[2][2] - a[0][2] * a[2][0];
    let c12 = a[0][1] * a[2][0] - a[0][0] * a[2][1];
    let c22 = a[0][0] * a[1][1] - a[0][1] * a[1][0];

    let inv_det = 1.0 / det;
    let x0 = (c00 * b[0] + c01 * b[1] + c02 * b[2]) * inv_det;
    let x1 = (c01 * b[0] + c11 * b[1] + c12 * b[2]) * inv_det;
    let x2 = (c02 * b[0] + c12 * b[1] + c22 * b[2]) * inv_det;

    if x0.is_finite() && x1.is_finite() && x2.is_finite() {
        Some([x0, x1, x2])
    } else {
        None
    }
}
