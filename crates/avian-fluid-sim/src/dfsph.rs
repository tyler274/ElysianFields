//! Divergence-Free Smoothed Particle Hydrodynamics (DFSPH) solver.
//!
//! Implements the density-error and divergence-free velocity projection passes
//! of Bender & Koschier (2015, 2017), cubic-spline kernels, Akinci-style surface
//! tension and rigid boundary sampling, and two-way buoyancy and drag impulses
//! for `avian3d` rigid bodies.

use std::collections::BTreeMap;
use std::f32::consts::PI;

use serde::{Deserialize, Serialize};

use crate::spatial_hash::{SpatialHashConfig, SpatialHashGrid};
use crate::{
    FluidSimError, check_non_negative_finite, check_positive_finite, quat_conj, quat_rotate,
    vec3_add, vec3_clamp_len, vec3_cross, vec3_dot, vec3_len, vec3_len_sq, vec3_scale, vec3_sub,
};

/// Configuration parameters for [`DfsphSolver`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DfsphConfig {
    /// Kernel support radius `h` in meters (typically `2 * particle_spacing`).
    pub smoothing_length: f32,
    /// Visual/collision particle radius in meters.
    pub particle_radius: f32,
    /// Fluid rest density `rho_0` in `kg/m^3` (water = `1000.0`).
    pub rest_density: f32,
    /// Dynamic viscosity coefficient `mu`.
    pub dynamic_viscosity: f32,
    /// Surface-tension cohesion strength (Akinci-style pairwise cohesion).
    pub surface_tension: f32,
    /// Gravity acceleration `[gx, gy, gz]` in `m/s^2`.
    pub gravity: [f32; 3],
    /// Maximum iterations for the constant-density solver.
    pub max_density_iterations: u32,
    /// Maximum iterations for the divergence-free solver.
    pub max_divergence_iterations: u32,
    /// Relative average density error target (e.g. `0.005` = `0.5%`).
    pub max_density_error: f32,
    /// Relative average divergence error target.
    pub max_divergence_error: f32,
    /// CFL safety factor in `(0, 1]`.
    pub cfl_factor: f32,
    /// Velocity magnitude clamp in `m/s`.
    pub max_speed: f32,
    /// Restitution factor against rigid boundaries in `[0, 1]`.
    pub boundary_restitution: f32,
    /// Tangential friction factor against rigid boundaries in `[0, 1]`.
    pub boundary_friction: f32,
    /// Hydrodynamic drag gain used during two-way rigid-body impulse calculation.
    pub drag_coefficient: f32,
    /// Multiplier for buoyancy impulse returned to dynamic rigid bodies.
    pub buoyancy_scale: f32,
    /// Minimum allowed substep duration in seconds.
    pub min_dt: f32,
    /// Maximum allowed substep duration in seconds.
    pub max_dt: f32,
    /// Spatial-hash bucket count (power of two).
    pub hash_table_size: usize,
    /// Optional axis-aligned container minimum bound `[x, y, z]`.
    pub domain_min: Option<[f32; 3]>,
    /// Optional axis-aligned container maximum bound `[x, y, z]`.
    pub domain_max: Option<[f32; 3]>,
}

impl Default for DfsphConfig {
    fn default() -> Self {
        Self {
            smoothing_length: 0.12,
            particle_radius: 0.03,
            rest_density: 1000.0,
            dynamic_viscosity: 0.02,
            surface_tension: 0.05,
            gravity: [0.0, -9.81, 0.0],
            max_density_iterations: 16,
            max_divergence_iterations: 12,
            max_density_error: 0.005,
            max_divergence_error: 0.01,
            cfl_factor: 0.4,
            max_speed: 25.0,
            boundary_restitution: 0.15,
            boundary_friction: 0.08,
            drag_coefficient: 0.6,
            buoyancy_scale: 1.0,
            min_dt: 1.0 / 480.0,
            max_dt: 1.0 / 60.0,
            hash_table_size: 4096,
            domain_min: Some([-2.0, 0.0, -2.0]),
            domain_max: Some([2.0, 4.0, 2.0]),
        }
    }
}

impl DfsphConfig {
    /// Validates all DFSPH parameters.
    pub fn validate(&self) -> Result<(), FluidSimError> {
        check_positive_finite("smoothing_length", self.smoothing_length)?;
        check_positive_finite("particle_radius", self.particle_radius)?;
        check_positive_finite("rest_density", self.rest_density)?;
        check_non_negative_finite("dynamic_viscosity", self.dynamic_viscosity)?;
        check_non_negative_finite("surface_tension", self.surface_tension)?;
        check_positive_finite("max_density_error", self.max_density_error)?;
        check_positive_finite("max_divergence_error", self.max_divergence_error)?;
        check_positive_finite("cfl_factor", self.cfl_factor)?;
        check_positive_finite("max_speed", self.max_speed)?;
        check_non_negative_finite("boundary_restitution", self.boundary_restitution)?;
        check_non_negative_finite("boundary_friction", self.boundary_friction)?;
        check_non_negative_finite("drag_coefficient", self.drag_coefficient)?;
        check_non_negative_finite("buoyancy_scale", self.buoyancy_scale)?;
        check_positive_finite("min_dt", self.min_dt)?;
        check_positive_finite("max_dt", self.max_dt)?;
        if self.hash_table_size == 0 || !self.hash_table_size.is_power_of_two() {
            return Err(FluidSimError::InvalidTableSize(self.hash_table_size));
        }
        Ok(())
    }
}

/// Evaluates the 3D cubic-spline SPH smoothing kernel `W(r, h)` with compact support `r <= h`.
#[inline]
#[must_use]
pub fn cubic_spline_w(r: f32, h: f32) -> f32 {
    if !r.is_finite() || !h.is_finite() || h <= 0.0 || r < 0.0 || r >= h {
        return 0.0;
    }
    let q = r / h;
    let sigma = 8.0 / (PI * h * h * h);
    if q <= 0.5 {
        let q2 = q * q;
        sigma * (6.0 * (q2 * q - q2) + 1.0)
    } else {
        let t = 1.0 - q;
        sigma * 2.0 * t * t * t
    }
}

/// Evaluates the 3D cubic-spline kernel gradient `grad_x W(x_i - x_j, h)`.
#[inline]
#[must_use]
pub fn cubic_spline_grad(r_vec: [f32; 3], h: f32) -> [f32; 3] {
    let r_sq = vec3_len_sq(r_vec);
    if !h.is_finite() || h <= 0.0 || !r_sq.is_finite() || r_sq <= 1e-12 || r_sq >= h * h {
        return [0.0; 3];
    }
    let r = r_sq.sqrt();
    let q = r / h;
    let sigma = 8.0 / (PI * h * h * h);
    let dw_dq = if q <= 0.5 {
        sigma * (18.0 * q * q - 12.0 * q)
    } else {
        let t = 1.0 - q;
        sigma * (-6.0 * t * t)
    };
    let coeff = dw_dq / (h * r);
    vec3_scale(r_vec, coeff)
}

/// Analytic primitive shapes coupled with DFSPH and Mixed-MPM solvers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum FluidBoundaryShape {
    /// Oriented box with local half-extents `[hx, hy, hz]`.
    Box { half_extents: [f32; 3] },
    /// Sphere with radius in meters.
    Sphere { radius: f32 },
    /// Y-aligned capsule with cylindrical half-height and hemispherical cap radius.
    Capsule { half_height: f32, radius: f32 },
    /// Infinite plane passing through the body origin with unit local normal.
    Plane { normal: [f32; 3] },
}

impl FluidBoundaryShape {
    /// Evaluates signed distance (negative inside) and outward unit normal in world space.
    #[must_use]
    pub fn signed_distance_and_normal(
        &self,
        body_pos: [f32; 3],
        body_rot: [f32; 4],
        world_point: [f32; 3],
    ) -> (f32, [f32; 3]) {
        let inv_rot = quat_conj(body_rot);
        let local_p = quat_rotate(inv_rot, vec3_sub(world_point, body_pos));

        let (dist, local_n) = match *self {
            Self::Sphere { radius } => {
                let len = vec3_len(local_p);
                if len > 1e-6 {
                    (len - radius, vec3_scale(local_p, 1.0 / len))
                } else {
                    (-radius, [0.0, 1.0, 0.0])
                }
            }
            Self::Box { half_extents } => {
                let q = [
                    local_p[0].abs() - half_extents[0],
                    local_p[1].abs() - half_extents[1],
                    local_p[2].abs() - half_extents[2],
                ];
                let out_x = q[0].max(0.0);
                let out_y = q[1].max(0.0);
                let out_z = q[2].max(0.0);
                let outside_len = (out_x * out_x + out_y * out_y + out_z * out_z).sqrt();
                let inside_max = q[0].max(q[1]).max(q[2]);
                if outside_len > 1e-6 {
                    let n = [
                        out_x.copysign(local_p[0]) / outside_len,
                        out_y.copysign(local_p[1]) / outside_len,
                        out_z.copysign(local_p[2]) / outside_len,
                    ];
                    (outside_len, n)
                } else {
                    let mut n = [0.0; 3];
                    if q[0] >= q[1] && q[0] >= q[2] {
                        n[0] = if local_p[0] >= 0.0 { 1.0 } else { -1.0 };
                    } else if q[1] >= q[2] {
                        n[1] = if local_p[1] >= 0.0 { 1.0 } else { -1.0 };
                    } else {
                        n[2] = if local_p[2] >= 0.0 { 1.0 } else { -1.0 };
                    }
                    (inside_max, n)
                }
            }
            Self::Capsule {
                half_height,
                radius,
            } => {
                let clamped_y = local_p[1].clamp(-half_height, half_height);
                let diff = [local_p[0], local_p[1] - clamped_y, local_p[2]];
                let len = vec3_len(diff);
                if len > 1e-6 {
                    (len - radius, vec3_scale(diff, 1.0 / len))
                } else {
                    (-radius, [0.0, 1.0, 0.0])
                }
            }
            Self::Plane { normal } => {
                let n_len = vec3_len(normal).max(1e-6);
                let unit_n = vec3_scale(normal, 1.0 / n_len);
                (vec3_dot(local_p, unit_n), unit_n)
            }
        };

        let world_n = quat_rotate(body_rot, local_n);
        (dist, world_n)
    }
}

/// Snapshot of a rigid-body collider synchronized from `avian3d`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RigidBodyProxy {
    /// Stable identifier linking back to an ECS entity / [`crate::FluidBoundaryCollider`].
    pub id: u64,
    /// World-space center position.
    pub position: [f32; 3],
    /// World-space orientation quaternion `[x, y, z, w]`.
    pub rotation: [f32; 4],
    /// World-space linear velocity.
    pub linear_velocity: [f32; 3],
    /// World-space angular velocity.
    pub angular_velocity: [f32; 3],
    /// Body mass in kilograms (`0.0` for static/kinematic bodies).
    pub mass: f32,
    /// Geometric boundary shape.
    pub shape: FluidBoundaryShape,
    /// Whether fluid impulses should be fed back onto this body.
    pub is_dynamic: bool,
}

impl RigidBodyProxy {
    /// Velocity of a world-space point on this rigid body.
    #[inline]
    #[must_use]
    pub fn point_velocity(&self, world_point: [f32; 3]) -> [f32; 3] {
        let r = vec3_sub(world_point, self.position);
        vec3_add(self.linear_velocity, vec3_cross(self.angular_velocity, r))
    }
}

/// Akinci boundary particle sampled from a rigid-body surface.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundarySample {
    /// World-space boundary sample position.
    pub position: [f32; 3],
    /// Outward surface normal at the sample.
    pub normal: [f32; 3],
    /// Akinci effective boundary volume `V_b = 1 / sum W`.
    pub volume: f32,
    /// Instantaneous surface velocity.
    pub velocity: [f32; 3],
    /// Optional owning rigid-body id.
    pub body_id: Option<u64>,
}

/// Samples Akinci boundary particles on a [`RigidBodyProxy`] surface and computes
/// their normalized effective volumes `V_b = 1 / sum_k W(x_b - x_k)`.
#[must_use]
pub fn sample_boundary_particles(
    body: &RigidBodyProxy,
    spacing: f32,
    smoothing_length: f32,
) -> Vec<BoundarySample> {
    let spacing = if spacing.is_finite() {
        spacing.max(0.01)
    } else {
        0.05
    };
    let mut local_points: Vec<([f32; 3], [f32; 3])> = Vec::new();

    match body.shape {
        FluidBoundaryShape::Box { half_extents } => {
            let hx = if half_extents[0].is_finite() {
                half_extents[0].max(0.0)
            } else {
                0.0
            };
            let hy = if half_extents[1].is_finite() {
                half_extents[1].max(0.0)
            } else {
                0.0
            };
            let hz = if half_extents[2].is_finite() {
                half_extents[2].max(0.0)
            } else {
                0.0
            };
            let nx = ((2.0 * hx / spacing).ceil() as usize).clamp(1, 32);
            let ny = ((2.0 * hy / spacing).ceil() as usize).clamp(1, 32);
            let nz = ((2.0 * hz / spacing).ceil() as usize).clamp(1, 32);
            for ix in 0..=nx {
                let x = -hx + 2.0 * hx * (ix as f32 / nx as f32);
                for iz in 0..=nz {
                    let z = -hz + 2.0 * hz * (iz as f32 / nz as f32);
                    local_points.push(([x, -hy, z], [0.0, -1.0, 0.0]));
                    local_points.push(([x, hy, z], [0.0, 1.0, 0.0]));
                }
            }
            for ix in 0..=nx {
                let x = -hx + 2.0 * hx * (ix as f32 / nx as f32);
                for iy in 1..ny {
                    let y = -hy + 2.0 * hy * (iy as f32 / ny as f32);
                    local_points.push(([x, y, -hz], [0.0, 0.0, -1.0]));
                    local_points.push(([x, y, hz], [0.0, 0.0, 1.0]));
                }
            }
            for iy in 1..ny {
                let y = -hy + 2.0 * hy * (iy as f32 / ny as f32);
                for iz in 1..nz {
                    let z = -hz + 2.0 * hz * (iz as f32 / nz as f32);
                    local_points.push(([-hx, y, z], [-1.0, 0.0, 0.0]));
                    local_points.push(([hx, y, z], [1.0, 0.0, 0.0]));
                }
            }
        }
        FluidBoundaryShape::Sphere { radius } => {
            let radius = if radius.is_finite() {
                radius.max(0.0)
            } else {
                0.0
            };
            let count =
                ((4.0 * PI * radius * radius / (spacing * spacing)).ceil() as usize).clamp(12, 256);
            let golden_angle = PI * (3.0 - 5.0_f32.sqrt());
            for i in 0..count {
                let y = 1.0 - (i as f32 / (count - 1) as f32) * 2.0;
                let r_ring = (1.0 - y * y).max(0.0).sqrt();
                let theta = golden_angle * i as f32;
                let n = [theta.cos() * r_ring, y, theta.sin() * r_ring];
                local_points.push((vec3_scale(n, radius), n));
            }
        }
        FluidBoundaryShape::Capsule {
            half_height,
            radius,
        } => {
            let half_height = if half_height.is_finite() {
                half_height.max(0.0)
            } else {
                0.0
            };
            let radius = if radius.is_finite() {
                radius.max(0.0)
            } else {
                0.0
            };
            let rings = ((2.0 * half_height / spacing).ceil() as usize).clamp(2, 64);
            let around = ((2.0 * PI * radius / spacing).ceil() as usize).clamp(8, 32);
            for iy in 0..=rings {
                let y = -half_height + 2.0 * half_height * (iy as f32 / rings as f32);
                for ia in 0..around {
                    let angle = 2.0 * PI * (ia as f32 / around as f32);
                    let n = [angle.cos(), 0.0, angle.sin()];
                    local_points.push(([n[0] * radius, y, n[2] * radius], n));
                }
            }
            for sign in [-1.0_f32, 1.0_f32] {
                local_points.push(([0.0, sign * (half_height + radius), 0.0], [0.0, sign, 0.0]));
            }
        }
        FluidBoundaryShape::Plane { normal } => {
            let n_len = vec3_len(normal).max(1e-6);
            let unit_n = vec3_scale(normal, 1.0 / n_len);
            let up_ref = if unit_n[1].abs() < 0.9 {
                [0.0, 1.0, 0.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            let t1_raw = vec3_cross(unit_n, up_ref);
            let t1 = vec3_scale(t1_raw, 1.0 / vec3_len(t1_raw).max(1e-6));
            let t2 = vec3_cross(unit_n, t1);
            let spacing_f = spacing;
            for ix in -4..=4 {
                for iz in -4..=4 {
                    let offset = vec3_add(
                        vec3_scale(t1, ix as f32 * spacing_f),
                        vec3_scale(t2, iz as f32 * spacing_f),
                    );
                    local_points.push((offset, unit_n));
                }
            }
        }
    }

    let mut samples: Vec<BoundarySample> = local_points
        .into_iter()
        .map(|(lp, ln)| {
            let wp = vec3_add(body.position, quat_rotate(body.rotation, lp));
            let wn = quat_rotate(body.rotation, ln);
            BoundarySample {
                position: wp,
                normal: wn,
                volume: spacing * spacing * spacing,
                velocity: body.point_velocity(wp),
                body_id: Some(body.id),
            }
        })
        .collect();

    // Compute Akinci effective volumes: V_b = 1 / sum_k W(x_b - x_k).
    let positions: Vec<[f32; 3]> = samples.iter().map(|s| s.position).collect();
    for sample in &mut samples {
        let mut w_sum = 0.0_f32;
        for pos in &positions {
            let d = vec3_len(vec3_sub(sample.position, *pos));
            w_sum += cubic_spline_w(d, smoothing_length);
        }
        if w_sum > 1e-6 {
            sample.volume = 1.0 / w_sum;
        }
    }

    samples
}

/// Accumulated two-way fluid impulse to apply to an `avian3d` dynamic rigid body.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct RigidBodyImpulse {
    /// Target rigid-body identifier.
    pub body_id: u64,
    /// Linear impulse in `N*s` (`kg*m/s`).
    pub linear_impulse: [f32; 3],
    /// Angular impulse in `N*m*s`.
    pub angular_impulse: [f32; 3],
    /// Number of fluid particles interacting with this body in the step.
    pub submerged_particles: usize,
}

/// Diagnostic telemetry produced by each [`DfsphSolver::step`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct DfsphMetrics {
    /// Iterations executed by the constant-density solver.
    pub density_iterations: u32,
    /// Iterations executed by the divergence-free solver.
    pub divergence_iterations: u32,
    /// Average relative density compression error `(max(rho, rho_0) - rho_0) / rho_0`.
    pub avg_density_error: f32,
    /// Maximum relative density compression error across all particles.
    pub max_density_error: f32,
    /// Average positive divergence error (`D rho / Dt / rho_0`).
    pub avg_divergence_error: f32,
    /// CFL-recommended timestep for the next frame.
    pub cfl_dt: f32,
    /// Total kinetic energy `sum 0.5 * m * |v|^2` in Joules.
    pub kinetic_energy: f32,
    /// Number of boundary/domain contact resolutions in this step.
    pub boundary_contacts: usize,
}

/// CPU reference Divergence-Free SPH solver with zero heap churn per step after init.
#[derive(Debug, Clone)]
pub struct DfsphSolver {
    config: DfsphConfig,
    positions: Vec<[f32; 3]>,
    velocities: Vec<[f32; 3]>,
    accelerations: Vec<[f32; 3]>,
    densities: Vec<f32>,
    alpha_factors: Vec<f32>,
    density_adv: Vec<f32>,
    density_div: Vec<f32>,
    kappa: Vec<f32>,
    masses: Vec<f32>,
    neighbor_counts: Vec<u32>,
    fluid_grid: SpatialHashGrid,
    boundary_samples: Vec<BoundarySample>,
    boundary_positions: Vec<[f32; 3]>,
    boundary_grid: SpatialHashGrid,
    last_metrics: DfsphMetrics,
}

impl DfsphSolver {
    /// Creates an empty DFSPH solver with validated configuration.
    pub fn new(config: DfsphConfig) -> Result<Self, FluidSimError> {
        config.validate()?;
        let hash_cfg = SpatialHashConfig {
            cell_size: config.smoothing_length,
            table_size: config.hash_table_size,
            max_neighbors: 96,
        };
        Ok(Self {
            config,
            positions: Vec::new(),
            velocities: Vec::new(),
            accelerations: Vec::new(),
            densities: Vec::new(),
            alpha_factors: Vec::new(),
            density_adv: Vec::new(),
            density_div: Vec::new(),
            kappa: Vec::new(),
            masses: Vec::new(),
            neighbor_counts: Vec::new(),
            fluid_grid: SpatialHashGrid::new(hash_cfg)?,
            boundary_samples: Vec::new(),
            boundary_positions: Vec::new(),
            boundary_grid: SpatialHashGrid::new(hash_cfg)?,
            last_metrics: DfsphMetrics::default(),
        })
    }

    /// Spawns a regular 3D block of fluid particles spaced at `spacing` with mass `rest_density * spacing^3`.
    pub fn spawn_block(
        &mut self,
        min_corner: [f32; 3],
        counts: [usize; 3],
        spacing: f32,
        initial_velocity: [f32; 3],
    ) {
        let mass = self.config.rest_density * spacing * spacing * spacing;
        let extra = counts[0] * counts[1] * counts[2];
        self.reserve(self.positions.len() + extra);
        for iz in 0..counts[2] {
            for iy in 0..counts[1] {
                for ix in 0..counts[0] {
                    let pos = [
                        min_corner[0] + ix as f32 * spacing,
                        min_corner[1] + iy as f32 * spacing,
                        min_corner[2] + iz as f32 * spacing,
                    ];
                    self.push_particle(pos, initial_velocity, mass);
                }
            }
        }
    }

    /// Reserves backing storage for `capacity` fluid particles.
    pub fn reserve(&mut self, capacity: usize) {
        self.positions
            .reserve(capacity.saturating_sub(self.positions.len()));
        self.velocities
            .reserve(capacity.saturating_sub(self.velocities.len()));
        self.accelerations
            .reserve(capacity.saturating_sub(self.accelerations.len()));
        self.densities
            .reserve(capacity.saturating_sub(self.densities.len()));
        self.alpha_factors
            .reserve(capacity.saturating_sub(self.alpha_factors.len()));
        self.density_adv
            .reserve(capacity.saturating_sub(self.density_adv.len()));
        self.density_div
            .reserve(capacity.saturating_sub(self.density_div.len()));
        self.kappa
            .reserve(capacity.saturating_sub(self.kappa.len()));
        self.masses
            .reserve(capacity.saturating_sub(self.masses.len()));
        self.neighbor_counts
            .reserve(capacity.saturating_sub(self.neighbor_counts.len()));
        self.fluid_grid.reserve(capacity);
    }

    /// Adds a single fluid particle.
    pub fn push_particle(&mut self, position: [f32; 3], velocity: [f32; 3], mass: f32) {
        self.positions.push(position);
        self.velocities.push(velocity);
        self.accelerations.push([0.0; 3]);
        self.densities.push(self.config.rest_density);
        self.alpha_factors.push(0.0);
        self.density_adv.push(self.config.rest_density);
        self.density_div.push(0.0);
        self.kappa.push(0.0);
        self.masses.push(mass.max(1e-6));
        self.neighbor_counts.push(0);
    }

    /// Replaces the static/dynamic Akinci boundary particle set and rebuilds its spatial hash.
    pub fn set_boundary_samples(&mut self, samples: Vec<BoundarySample>) {
        self.boundary_positions.clear();
        self.boundary_positions.reserve(samples.len());
        for sample in &samples {
            self.boundary_positions.push(sample.position);
        }
        self.boundary_samples = samples;
        self.boundary_grid.rebuild(&self.boundary_positions);
    }

    /// Returns the solver configuration.
    #[must_use]
    pub const fn config(&self) -> &DfsphConfig {
        &self.config
    }

    /// Returns the number of fluid particles.
    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.positions.len()
    }

    /// Returns particle positions.
    #[must_use]
    pub fn positions(&self) -> &[[f32; 3]] {
        &self.positions
    }

    /// Returns particle velocities.
    #[must_use]
    pub fn velocities(&self) -> &[[f32; 3]] {
        &self.velocities
    }

    /// Returns mutable particle velocities (used by two-way wet-cloth coupling).
    pub fn velocities_mut(&mut self) -> &mut [[f32; 3]] {
        &mut self.velocities
    }

    /// Returns particle masses.
    #[must_use]
    pub fn masses(&self) -> &[f32] {
        &self.masses
    }

    /// Returns per-particle densities from the most recent step.
    #[must_use]
    pub fn densities(&self) -> &[f32] {
        &self.densities
    }

    /// Returns diagnostic telemetry from the most recent step.
    #[must_use]
    pub const fn last_metrics(&self) -> &DfsphMetrics {
        &self.last_metrics
    }

    /// Returns the GPU layout descriptor for the internal fluid spatial-hash grid.
    #[must_use]
    pub fn spatial_hash_layout(&self) -> crate::spatial_hash::SpatialHashBufferLayout {
        self.fluid_grid.gpu_buffer_layout()
    }

    /// Advances the DFSPH solver by `dt` seconds against `bodies`, returning two-way
    /// impulses for dynamic rigid bodies.
    pub fn step(&mut self, dt: f32, bodies: &[RigidBodyProxy]) -> Vec<RigidBodyImpulse> {
        let count = self.positions.len();
        if count == 0 || !dt.is_finite() || dt <= 0.0 {
            self.last_metrics = DfsphMetrics::default();
            return Vec::new();
        }
        let dt = dt.clamp(self.config.min_dt, self.config.max_dt);

        // 1. Rebuild spatial hash grid for current fluid positions.
        self.fluid_grid.rebuild(&self.positions);

        // 2. Compute densities and DFSPH stiffness factors alpha_i.
        self.compute_densities_and_alphas();

        // 3. Divergence-free velocity projection (corrects compression divergence).
        let (div_iters, avg_div_err) = self.correct_divergence_error(dt);

        // 4. Accumulate non-pressure forces (gravity, viscosity, surface tension).
        self.compute_non_pressure_accelerations();

        // 5. Predict tentative velocities v* = v + dt * a.
        for i in 0..count {
            self.velocities[i] = vec3_clamp_len(
                vec3_add(self.velocities[i], vec3_scale(self.accelerations[i], dt)),
                self.config.max_speed,
            );
        }

        // 6. Constant-density velocity projection.
        let (dens_iters, avg_dens_err, max_dens_err) = self.correct_density_error(dt);

        // 7. Advect positions and resolve rigid-body/domain collisions + buoyancy/drag.
        let mut max_speed_seen = 0.0_f32;
        let mut kinetic_energy = 0.0_f32;
        let mut boundary_contacts = 0usize;
        let mut impulse_map: BTreeMap<u64, RigidBodyImpulse> = BTreeMap::new();

        for i in 0..count {
            let v = vec3_clamp_len(self.velocities[i], self.config.max_speed);
            self.velocities[i] = v;
            self.positions[i] = vec3_add(self.positions[i], vec3_scale(v, dt));

            // Analytic rigid-body coupling (collision, buoyancy, hydrodynamic drag).
            for body in bodies {
                let (dist, normal) = body.shape.signed_distance_and_normal(
                    body.position,
                    body.rotation,
                    self.positions[i],
                );
                let penetration = self.config.particle_radius - dist;
                if penetration > 0.0 {
                    boundary_contacts += 1;
                    let push_pos = vec3_add(self.positions[i], vec3_scale(normal, penetration));
                    let body_vel = body.point_velocity(push_pos);
                    let rel_v = vec3_sub(self.velocities[i], body_vel);
                    let vn = vec3_dot(rel_v, normal);

                    let old_v = self.velocities[i];
                    let mut new_rel_v = rel_v;
                    if vn < 0.0 {
                        let normal_resp = -(1.0 + self.config.boundary_restitution) * vn;
                        new_rel_v = vec3_add(new_rel_v, vec3_scale(normal, normal_resp));
                        // Tangential friction.
                        let tangent = vec3_sub(rel_v, vec3_scale(normal, vn));
                        new_rel_v = vec3_sub(
                            new_rel_v,
                            vec3_scale(tangent, self.config.boundary_friction),
                        );
                    }
                    // Hydrodynamic drag coupling.
                    let drag_blend = (self.config.drag_coefficient * dt).clamp(0.0, 0.5);
                    new_rel_v = vec3_scale(new_rel_v, 1.0 - drag_blend);

                    self.positions[i] = push_pos;
                    self.velocities[i] =
                        vec3_clamp_len(vec3_add(body_vel, new_rel_v), self.config.max_speed);

                    if body.is_dynamic {
                        let p_mass = self.masses[i];
                        let fluid_dv = vec3_sub(self.velocities[i], old_v);
                        // Equal-and-opposite collision/drag impulse onto the rigid body.
                        let mut impulse = vec3_scale(fluid_dv, -p_mass);
                        // Archimedes buoyancy impulse opposing gravity on displaced fluid mass.
                        let buoyancy_force =
                            vec3_scale(self.config.gravity, -p_mass * self.config.buoyancy_scale);
                        impulse = vec3_add(impulse, vec3_scale(buoyancy_force, dt));

                        let lever = vec3_sub(push_pos, body.position);
                        let ang_impulse = vec3_cross(lever, impulse);

                        let entry =
                            impulse_map
                                .entry(body.id)
                                .or_insert_with(|| RigidBodyImpulse {
                                    body_id: body.id,
                                    ..RigidBodyImpulse::default()
                                });
                        entry.linear_impulse = vec3_add(entry.linear_impulse, impulse);
                        entry.angular_impulse = vec3_add(entry.angular_impulse, ang_impulse);
                        entry.submerged_particles += 1;
                    }
                } else if body.is_dynamic && dist < self.config.smoothing_length {
                    // Near-surface soft buoyancy & viscous drag for partially submerged bodies.
                    let weight = 1.0 - dist / self.config.smoothing_length;
                    let p_mass = self.masses[i];
                    let body_vel = body.point_velocity(self.positions[i]);
                    let rel_v = vec3_sub(self.velocities[i], body_vel);
                    let drag_impulse =
                        vec3_scale(rel_v, p_mass * self.config.drag_coefficient * weight * dt);
                    let buoyancy_impulse = vec3_scale(
                        self.config.gravity,
                        -p_mass * self.config.buoyancy_scale * weight * dt * 0.5,
                    );
                    let total_impulse = vec3_add(drag_impulse, buoyancy_impulse);
                    let lever = vec3_sub(self.positions[i], body.position);
                    let entry = impulse_map
                        .entry(body.id)
                        .or_insert_with(|| RigidBodyImpulse {
                            body_id: body.id,
                            ..RigidBodyImpulse::default()
                        });
                    entry.linear_impulse = vec3_add(entry.linear_impulse, total_impulse);
                    entry.angular_impulse =
                        vec3_add(entry.angular_impulse, vec3_cross(lever, total_impulse));
                    entry.submerged_particles += 1;
                }
            }

            // Optional axis-aligned container bounds.
            if let (Some(dmin), Some(dmax)) = (self.config.domain_min, self.config.domain_max) {
                let r = self.config.particle_radius;
                for axis in 0..3 {
                    if self.positions[i][axis] < dmin[axis] + r {
                        self.positions[i][axis] = dmin[axis] + r;
                        if self.velocities[i][axis] < 0.0 {
                            self.velocities[i][axis] =
                                -self.velocities[i][axis] * self.config.boundary_restitution;
                            for other in 0..3 {
                                if other != axis {
                                    self.velocities[i][other] *=
                                        1.0 - self.config.boundary_friction;
                                }
                            }
                            boundary_contacts += 1;
                        }
                    } else if self.positions[i][axis] > dmax[axis] - r {
                        self.positions[i][axis] = dmax[axis] - r;
                        if self.velocities[i][axis] > 0.0 {
                            self.velocities[i][axis] =
                                -self.velocities[i][axis] * self.config.boundary_restitution;
                            for other in 0..3 {
                                if other != axis {
                                    self.velocities[i][other] *=
                                        1.0 - self.config.boundary_friction;
                                }
                            }
                            boundary_contacts += 1;
                        }
                    }
                }
            }

            let speed_sq = vec3_len_sq(self.velocities[i]);
            max_speed_seen = max_speed_seen.max(speed_sq.sqrt());
            kinetic_energy += 0.5 * self.masses[i] * speed_sq;
        }

        let cfl_dt = (self.config.cfl_factor * self.config.particle_radius * 2.0
            / max_speed_seen.max(1e-4))
        .clamp(self.config.min_dt, self.config.max_dt);

        self.last_metrics = DfsphMetrics {
            density_iterations: dens_iters,
            divergence_iterations: div_iters,
            avg_density_error: avg_dens_err,
            max_density_error: max_dens_err,
            avg_divergence_error: avg_div_err,
            cfl_dt,
            kinetic_energy,
            boundary_contacts,
        };

        impulse_map.into_values().collect()
    }

    fn compute_densities_and_alphas(&mut self) {
        let count = self.positions.len();
        let h = self.config.smoothing_length;
        let rho0 = self.config.rest_density;
        let self_w = cubic_spline_w(0.0, h);
        // Regularize denominator relative to typical kernel gradient scale so isolated particles remain stable.
        let grad_scale = (rho0 / h).powi(2) * 1e-4;

        for i in 0..count {
            let xi = self.positions[i];
            let mut rho = self.masses[i] * self_w;
            let mut grad_sum = [0.0_f32; 3];
            let mut grad_sq_sum = 0.0_f32;
            let mut neighbors = 0u32;

            self.fluid_grid
                .for_each_neighbor_exact(xi, h, |j, xj, d_sq| {
                    if j == i {
                        return;
                    }
                    let d = d_sq.sqrt();
                    let mj = self.masses[j];
                    rho += mj * cubic_spline_w(d, h);
                    let g = vec3_scale(cubic_spline_grad(vec3_sub(xi, xj), h), mj);
                    grad_sum = vec3_add(grad_sum, g);
                    grad_sq_sum += vec3_len_sq(g);
                    neighbors += 1;
                });

            if !self.boundary_samples.is_empty() {
                self.boundary_grid
                    .for_each_neighbor_exact(xi, h, |b, xb, d_sq| {
                        let d = d_sq.sqrt();
                        let psi_b = rho0 * self.boundary_samples[b].volume;
                        rho += psi_b * cubic_spline_w(d, h);
                        let g = vec3_scale(cubic_spline_grad(vec3_sub(xi, xb), h), psi_b);
                        grad_sum = vec3_add(grad_sum, g);
                        grad_sq_sum += vec3_len_sq(g);
                    });
            }

            let denom = vec3_len_sq(grad_sum) + grad_sq_sum + grad_scale;
            self.densities[i] = rho.max(rho0 * 0.1);
            self.alpha_factors[i] = self.densities[i] / denom.max(1e-6);
            self.neighbor_counts[i] = neighbors;
        }
    }

    fn compute_non_pressure_accelerations(&mut self) {
        let count = self.positions.len();
        let h = self.config.smoothing_length;
        let mu = self.config.dynamic_viscosity;
        let gamma = self.config.surface_tension;
        let g = self.config.gravity;
        let inv_h = 1.0 / h;

        for i in 0..count {
            let xi = self.positions[i];
            let vi = self.velocities[i];
            let mut acc = g;

            if mu > 0.0 || gamma > 0.0 {
                self.fluid_grid
                    .for_each_neighbor_exact(xi, h, |j, xj, d_sq| {
                        if j == i || d_sq <= 1e-12 {
                            return;
                        }
                        let r_vec = vec3_sub(xi, xj);
                        let r = d_sq.sqrt();
                        let mj = self.masses[j];
                        let rhoj = self.densities[j].max(1e-3);

                        if mu > 0.0 {
                            let vj = self.velocities[j];
                            let grad_w = cubic_spline_grad(r_vec, h);
                            let v_ij = vec3_sub(vi, vj);
                            let factor = 2.0 * mu * (mj / rhoj) * vec3_dot(r_vec, grad_w)
                                / (d_sq + 0.01 * h * h);
                            acc = vec3_add(acc, vec3_scale(v_ij, factor));
                        }

                        if gamma > 0.0 && r < h {
                            let q = r * inv_h;
                            // Symmetric spline cohesion kernel (Akinci et al., 2013).
                            let cohesion = if q > 0.5 {
                                (1.0 - q).powi(3) * q.powi(3)
                            } else {
                                2.0 * (1.0 - q).powi(3) * q.powi(3) - (1.0 / 64.0)
                            };
                            let dir = vec3_scale(r_vec, 1.0 / r);
                            let k_ij = (2.0 * self.config.rest_density)
                                / (self.densities[i] + rhoj).max(1e-3);
                            let force_mag = -gamma * mj * cohesion * k_ij * 32.0;
                            acc = vec3_add(acc, vec3_scale(dir, force_mag));
                        }
                    });
            }

            self.accelerations[i] = vec3_clamp_len(acc, 500.0);
        }
    }

    fn correct_divergence_error(&mut self, dt: f32) -> (u32, f32) {
        let count = self.positions.len();
        let h = self.config.smoothing_length;
        let rho0 = self.config.rest_density;
        let mut iter = 0u32;
        let mut avg_err = 0.0_f32;

        while iter < self.config.max_divergence_iterations {
            let mut sum_div = 0.0_f32;
            let mut active = 0usize;

            for i in 0..count {
                let xi = self.positions[i];
                let vi = self.velocities[i];
                let mut div = 0.0_f32;

                self.fluid_grid
                    .for_each_neighbor_exact(xi, h, |j, xj, _d_sq| {
                        if j == i {
                            return;
                        }
                        let grad_w = cubic_spline_grad(vec3_sub(xi, xj), h);
                        let v_ij = vec3_sub(vi, self.velocities[j]);
                        div += self.masses[j] * vec3_dot(v_ij, grad_w);
                    });

                if !self.boundary_samples.is_empty() {
                    self.boundary_grid
                        .for_each_neighbor_exact(xi, h, |b, xb, _d_sq| {
                            let sample = &self.boundary_samples[b];
                            let grad_w = cubic_spline_grad(vec3_sub(xi, xb), h);
                            let v_ib = vec3_sub(vi, sample.velocity);
                            div += rho0 * sample.volume * vec3_dot(v_ib, grad_w);
                        });
                }

                // Only eliminate compression divergence (> 0) and ignore sparse free-surface noise.
                let div_clamped = if self.neighbor_counts[i] >= 4 {
                    div.max(0.0)
                } else {
                    0.0
                };
                self.density_div[i] = div_clamped;
                self.kappa[i] = div_clamped * self.alpha_factors[i] / dt;
                sum_div += div_clamped / rho0;
                if div_clamped > 0.0 {
                    active += 1;
                }
            }

            avg_err = sum_div / count as f32;
            if active == 0 || (iter >= 1 && avg_err <= self.config.max_divergence_error) {
                break;
            }

            for i in 0..count {
                let xi = self.positions[i];
                let ki_rho = self.kappa[i] / self.densities[i].max(1e-3);
                let mut dv = [0.0_f32; 3];

                self.fluid_grid
                    .for_each_neighbor_exact(xi, h, |j, xj, _d_sq| {
                        if j == i {
                            return;
                        }
                        let kj_rho = self.kappa[j] / self.densities[j].max(1e-3);
                        let grad_w = cubic_spline_grad(vec3_sub(xi, xj), h);
                        dv = vec3_sub(dv, vec3_scale(grad_w, self.masses[j] * (ki_rho + kj_rho)));
                    });

                if !self.boundary_samples.is_empty() {
                    self.boundary_grid
                        .for_each_neighbor_exact(xi, h, |b, xb, _d_sq| {
                            let sample = &self.boundary_samples[b];
                            let grad_w = cubic_spline_grad(vec3_sub(xi, xb), h);
                            dv = vec3_sub(dv, vec3_scale(grad_w, rho0 * sample.volume * ki_rho));
                        });
                }

                self.velocities[i] = vec3_clamp_len(
                    vec3_add(self.velocities[i], vec3_scale(dv, dt * 0.5)),
                    self.config.max_speed,
                );
            }

            iter += 1;
        }

        (iter, avg_err)
    }

    fn correct_density_error(&mut self, dt: f32) -> (u32, f32, f32) {
        let count = self.positions.len();
        let h = self.config.smoothing_length;
        let rho0 = self.config.rest_density;
        let inv_dt2 = 1.0 / (dt * dt);
        let mut iter = 0u32;
        let mut avg_err = 0.0_f32;
        let mut max_err = 0.0_f32;

        while iter < self.config.max_density_iterations {
            let mut sum_err = 0.0_f32;
            max_err = 0.0;

            for i in 0..count {
                let xi = self.positions[i];
                let vi = self.velocities[i];
                let mut div = 0.0_f32;

                self.fluid_grid
                    .for_each_neighbor_exact(xi, h, |j, xj, _d_sq| {
                        if j == i {
                            return;
                        }
                        let grad_w = cubic_spline_grad(vec3_sub(xi, xj), h);
                        let v_ij = vec3_sub(vi, self.velocities[j]);
                        div += self.masses[j] * vec3_dot(v_ij, grad_w);
                    });

                if !self.boundary_samples.is_empty() {
                    self.boundary_grid
                        .for_each_neighbor_exact(xi, h, |b, xb, _d_sq| {
                            let sample = &self.boundary_samples[b];
                            let grad_w = cubic_spline_grad(vec3_sub(xi, xb), h);
                            let v_ib = vec3_sub(vi, sample.velocity);
                            div += rho0 * sample.volume * vec3_dot(v_ib, grad_w);
                        });
                }

                let rho_star = (self.densities[i] + dt * div).max(rho0);
                let compression = rho_star - rho0;
                self.density_adv[i] = rho_star;
                self.kappa[i] = compression * self.alpha_factors[i] * inv_dt2;

                let rel = compression / rho0;
                sum_err += rel;
                max_err = max_err.max(rel);
            }

            avg_err = sum_err / count as f32;
            if iter >= 2 && avg_err <= self.config.max_density_error {
                break;
            }

            for i in 0..count {
                let xi = self.positions[i];
                let ki_rho = self.kappa[i] / self.densities[i].max(1e-3);
                let mut dv = [0.0_f32; 3];

                self.fluid_grid
                    .for_each_neighbor_exact(xi, h, |j, xj, _d_sq| {
                        if j == i {
                            return;
                        }
                        let kj_rho = self.kappa[j] / self.densities[j].max(1e-3);
                        let grad_w = cubic_spline_grad(vec3_sub(xi, xj), h);
                        dv = vec3_sub(dv, vec3_scale(grad_w, self.masses[j] * (ki_rho + kj_rho)));
                    });

                if !self.boundary_samples.is_empty() {
                    self.boundary_grid
                        .for_each_neighbor_exact(xi, h, |b, xb, _d_sq| {
                            let sample = &self.boundary_samples[b];
                            let grad_w = cubic_spline_grad(vec3_sub(xi, xb), h);
                            dv = vec3_sub(dv, vec3_scale(grad_w, rho0 * sample.volume * ki_rho));
                        });
                }

                self.velocities[i] = vec3_clamp_len(
                    vec3_add(self.velocities[i], vec3_scale(dv, dt * 0.5)),
                    self.config.max_speed,
                );
            }

            iter += 1;
        }

        (iter, avg_err, max_err)
    }
}
