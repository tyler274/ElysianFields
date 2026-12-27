//! Mixed Material Point Method (SIGGRAPH 2026, Daviet) and MLS-MPM (Hu et al., 2018)
//! solver supporting snow, elastoplastic, granular, and weakly compressible fluid modes.
//!
//! Uses a compact quadratic B-spline `3x3x3` particle-grid stencil, exact Jacobi 3x3
//! singular value decomposition for plastic yield projection, a mixed pressure-stress
//! dual update to avoid volumetric locking, CFL-safe substepping, and rigid-body
//! boundary coupling.

use std::collections::BTreeMap;
use std::f32::consts::PI;

use serde::{Deserialize, Serialize};

use crate::dfsph::{RigidBodyImpulse, RigidBodyProxy};
use crate::{
    FluidSimError, check_non_negative_finite, check_positive_finite, vec3_add, vec3_clamp_len,
    vec3_cross, vec3_dot, vec3_len_sq, vec3_scale, vec3_sub,
};

type Mat3 = [[f32; 3]; 3];

const MAT3_IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const MAT3_ZERO: Mat3 = [[0.0; 3]; 3];

/// Constitutive material mode for [`MixedMpmSolver`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MixedMpmMaterialMode {
    /// Fixed-corotated snow with singular-value compression/stretch yield and exponential hardening.
    Snow,
    /// Fixed-corotated hyperelastic solid with optional ductile yield clamping.
    Elastoplastic,
    /// Drucker-Prager granular medium (sand, soil, rubble) with friction angle projection.
    Granular,
    /// Weakly compressible fluid with Tait EOS pressure and viscous shear stress.
    Fluid,
}

/// Configuration for [`MixedMpmSolver`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MixedMpmConfig {
    /// Selected constitutive model.
    pub mode: MixedMpmMaterialMode,
    /// World-space origin of the background Eulerian grid.
    pub grid_origin: [f32; 3],
    /// Grid node counts `[nx, ny, nz]` (each axis in `[2, 256]`).
    pub grid_dims: [usize; 3],
    /// Uniform grid spacing `dx` in meters.
    pub cell_size: f32,
    /// Base Young's modulus `E` (Pascals).
    pub youngs_modulus: f32,
    /// Poisson's ratio `nu` in `(0, 0.495)`.
    pub poissons_ratio: f32,
    /// Snow/elastoplastic critical compression threshold `theta_c`.
    pub critical_compression: f32,
    /// Snow/elastoplastic critical stretch threshold `theta_s`.
    pub critical_stretch: f32,
    /// Exponential strain-hardening coefficient `xi` for snow.
    pub hardening_coeff: f32,
    /// Granular friction angle in degrees (Drucker-Prager cone).
    pub friction_angle_deg: f32,
    /// Fluid bulk stiffness `k` in Pascals (Tait EOS).
    pub fluid_stiffness: f32,
    /// Fluid dynamic viscosity coefficient.
    pub fluid_viscosity: f32,
    /// Mixed-MPM dual pressure relaxation gain (Daviet SIGGRAPH 2026 mixed update).
    pub mixed_pressure_relaxation: f32,
    /// Mixed-MPM grid compatibility iterations per substep.
    pub mixed_iterations: u32,
    /// Gravity acceleration `[gx, gy, gz]` in `m/s^2`.
    pub gravity: [f32; 3],
    /// Boundary friction coefficient in `[0, 1]`.
    pub boundary_friction: f32,
    /// CFL factor in `(0, 1]`.
    pub cfl_factor: f32,
    /// Maximum allowed substep count per `step(dt)` call.
    pub max_substeps: u32,
    /// Velocity magnitude clamp in `m/s`.
    pub max_speed: f32,
}

impl Default for MixedMpmConfig {
    fn default() -> Self {
        Self {
            mode: MixedMpmMaterialMode::Snow,
            grid_origin: [-1.0, 0.0, -1.0],
            grid_dims: [24, 24, 24],
            cell_size: 0.08,
            youngs_modulus: 1.4e5,
            poissons_ratio: 0.22,
            critical_compression: 2.5e-2,
            critical_stretch: 7.5e-3,
            hardening_coeff: 10.0,
            friction_angle_deg: 32.0,
            fluid_stiffness: 5.0e3,
            fluid_viscosity: 0.05,
            mixed_pressure_relaxation: 0.35,
            mixed_iterations: 2,
            gravity: [0.0, -9.81, 0.0],
            boundary_friction: 0.3,
            cfl_factor: 0.45,
            max_substeps: 16,
            max_speed: 20.0,
        }
    }
}

impl MixedMpmConfig {
    /// Validates grid dimensions and constitutive parameters.
    pub fn validate(&self) -> Result<(), FluidSimError> {
        for &d in &self.grid_dims {
            if !(2..=256).contains(&d) {
                return Err(FluidSimError::InvalidGridDimensions(self.grid_dims));
            }
        }
        check_positive_finite("cell_size", self.cell_size)?;
        check_positive_finite("youngs_modulus", self.youngs_modulus)?;
        if !self.poissons_ratio.is_finite()
            || self.poissons_ratio <= 0.0
            || self.poissons_ratio >= 0.495
        {
            return Err(FluidSimError::InvalidConfig {
                name: "poissons_ratio",
                value: self.poissons_ratio,
                reason: "must be in (0, 0.495)",
            });
        }
        check_non_negative_finite("critical_compression", self.critical_compression)?;
        check_non_negative_finite("critical_stretch", self.critical_stretch)?;
        check_non_negative_finite("hardening_coeff", self.hardening_coeff)?;
        check_non_negative_finite("friction_angle_deg", self.friction_angle_deg)?;
        check_positive_finite("fluid_stiffness", self.fluid_stiffness)?;
        check_non_negative_finite("fluid_viscosity", self.fluid_viscosity)?;
        check_non_negative_finite("mixed_pressure_relaxation", self.mixed_pressure_relaxation)?;
        check_non_negative_finite("boundary_friction", self.boundary_friction)?;
        check_positive_finite("cfl_factor", self.cfl_factor)?;
        check_positive_finite("max_speed", self.max_speed)?;
        Ok(())
    }

    /// Computes base Lame parameters `(mu_0, lambda_0)` from Young's modulus and Poisson's ratio.
    #[inline]
    #[must_use]
    pub fn lame_parameters(&self) -> (f32, f32) {
        let mu = self.youngs_modulus / (2.0 * (1.0 + self.poissons_ratio));
        let lambda = self.youngs_modulus * self.poissons_ratio
            / ((1.0 + self.poissons_ratio) * (1.0 - 2.0 * self.poissons_ratio));
        (mu, lambda)
    }

    /// World-space minimum corner of the Eulerian grid.
    #[must_use]
    pub const fn domain_min(&self) -> [f32; 3] {
        self.grid_origin
    }

    /// World-space maximum corner of the Eulerian grid.
    #[must_use]
    pub fn domain_max(&self) -> [f32; 3] {
        [
            self.grid_origin[0] + (self.grid_dims[0] - 1) as f32 * self.cell_size,
            self.grid_origin[1] + (self.grid_dims[1] - 1) as f32 * self.cell_size,
            self.grid_origin[2] + (self.grid_dims[2] - 1) as f32 * self.cell_size,
        ]
    }
}

/// Particle state for the Mixed-MPM / MLS-MPM solver.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MixedMpmParticle {
    /// World-space particle position.
    pub position: [f32; 3],
    /// World-space particle velocity.
    pub velocity: [f32; 3],
    /// APIC affine velocity field matrix `C_p`.
    pub affine_c: Mat3,
    /// Elastic deformation gradient `F_p`.
    pub deformation_f: Mat3,
    /// Accumulated plastic volume ratio determinant `J_p`.
    pub plastic_j: f32,
    /// Dual mixed pressure multiplier `p_mixed` (Daviet SIGGRAPH 2026 mixed formulation).
    pub mixed_pressure: f32,
    /// Particle mass in kilograms.
    pub mass: f32,
    /// Particle rest volume `V_p^0` in `m^3`.
    pub rest_volume: f32,
}

impl MixedMpmParticle {
    /// Creates a stress-free particle at `position`.
    #[must_use]
    pub fn new(position: [f32; 3], velocity: [f32; 3], mass: f32, rest_volume: f32) -> Self {
        Self {
            position,
            velocity,
            affine_c: MAT3_ZERO,
            deformation_f: MAT3_IDENTITY,
            plastic_j: 1.0,
            mixed_pressure: 0.0,
            mass: mass.max(1e-6),
            rest_volume: rest_volume.max(1e-9),
        }
    }
}

/// Diagnostic metrics produced by [`MixedMpmSolver::step`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MixedMpmMetrics {
    /// Number of CFL-safe substeps executed.
    pub substeps: u32,
    /// Peak particle speed observed during the step (`m/s`).
    pub max_speed: f32,
    /// Mean elastic Jacobian `det(F)` across all particles.
    pub mean_j: f32,
    /// Minimum elastic Jacobian `det(F)`.
    pub min_j: f32,
    /// Maximum elastic Jacobian `det(F)`.
    pub max_j: f32,
    /// Mean absolute dual mixed pressure multiplier.
    pub mean_abs_mixed_pressure: f32,
    /// Mean plastic hardening factor `exp(xi * (1 - J_p))`.
    pub snow_hardening_mean: f32,
    /// Total kinetic energy across all particles (Joules).
    pub kinetic_energy: f32,
    /// Number of boundary contact resolutions executed.
    pub boundary_contacts: usize,
}

/// Compact grid-node buffer for zero-heap-churn P2G/G2P sweeps.
#[derive(Debug, Clone, Copy)]
struct GridNode {
    momentum: [f32; 3],
    mass: f32,
    pressure: f32,
}

impl GridNode {
    const ZERO: Self = Self {
        momentum: [0.0; 3],
        mass: 0.0,
        pressure: 0.0,
    };
}

/// Mixed Material Point Method (SIGGRAPH 2026) / MLS-MPM solver.
#[derive(Debug, Clone)]
pub struct MixedMpmSolver {
    config: MixedMpmConfig,
    particles: Vec<MixedMpmParticle>,
    grid: Vec<GridNode>,
    inv_dx: f32,
    last_metrics: MixedMpmMetrics,
}

impl MixedMpmSolver {
    /// Constructs a new Mixed-MPM solver with validated configuration and pre-allocated grid.
    pub fn new(config: MixedMpmConfig) -> Result<Self, FluidSimError> {
        config.validate()?;
        let node_count = config.grid_dims[0] * config.grid_dims[1] * config.grid_dims[2];
        Ok(Self {
            config,
            particles: Vec::new(),
            grid: vec![GridNode::ZERO; node_count],
            inv_dx: 1.0 / config.cell_size,
            last_metrics: MixedMpmMetrics::default(),
        })
    }

    /// Spawns a structured block of particles inside the Eulerian domain.
    pub fn spawn_block(
        &mut self,
        min_corner: [f32; 3],
        counts: [usize; 3],
        spacing: f32,
        density: f32,
        initial_velocity: [f32; 3],
    ) {
        let rest_volume = spacing * spacing * spacing;
        let mass = density * rest_volume;
        self.particles.reserve(counts[0] * counts[1] * counts[2]);
        for iz in 0..counts[2] {
            for iy in 0..counts[1] {
                for ix in 0..counts[0] {
                    let pos = [
                        min_corner[0] + ix as f32 * spacing,
                        min_corner[1] + iy as f32 * spacing,
                        min_corner[2] + iz as f32 * spacing,
                    ];
                    self.particles.push(MixedMpmParticle::new(
                        pos,
                        initial_velocity,
                        mass,
                        rest_volume,
                    ));
                }
            }
        }
    }

    /// Adds a single particle.
    pub fn push_particle(&mut self, particle: MixedMpmParticle) {
        self.particles.push(particle);
    }

    /// Returns the solver configuration.
    #[must_use]
    pub const fn config(&self) -> &MixedMpmConfig {
        &self.config
    }

    /// Returns the number of active particles.
    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }

    /// Returns the particle slice.
    #[must_use]
    pub fn particles(&self) -> &[MixedMpmParticle] {
        &self.particles
    }

    /// Returns mutable particle slice (for two-way wet-cloth momentum feedback).
    pub fn particles_mut(&mut self) -> &mut [MixedMpmParticle] {
        &mut self.particles
    }

    /// Returns total number of background grid nodes.
    #[must_use]
    pub fn grid_node_count(&self) -> usize {
        self.grid.len()
    }

    /// Returns diagnostic metrics from the most recent step.
    #[must_use]
    pub const fn last_metrics(&self) -> &MixedMpmMetrics {
        &self.last_metrics
    }

    /// Advances the Mixed-MPM simulation by `frame_dt` using CFL-safe substepping.
    pub fn step(&mut self, frame_dt: f32, bodies: &[RigidBodyProxy]) -> Vec<RigidBodyImpulse> {
        if self.particles.is_empty() || !frame_dt.is_finite() || frame_dt <= 0.0 {
            self.last_metrics = MixedMpmMetrics::default();
            return Vec::new();
        }

        let max_v = self
            .particles
            .iter()
            .map(|p| vec3_len_sq(p.velocity).sqrt())
            .fold(0.0_f32, f32::max);
        let max_cfl_dt =
            (self.config.cfl_factor * self.config.cell_size / max_v.max(1.0)).max(1.0 / 2400.0);
        let raw_substeps = (frame_dt / max_cfl_dt).ceil() as u32;
        let substeps = raw_substeps.clamp(1, self.config.max_substeps.max(1));
        let dt = frame_dt / substeps as f32;

        let mut impulse_map: BTreeMap<u64, RigidBodyImpulse> = BTreeMap::new();
        let mut total_contacts = 0usize;

        for _ in 0..substeps {
            total_contacts += self.substep(dt, bodies, &mut impulse_map);
        }

        let mut max_speed = 0.0_f32;
        let mut sum_j = 0.0_f32;
        let mut min_j = f32::INFINITY;
        let mut max_j = f32::NEG_INFINITY;
        let mut sum_abs_p = 0.0_f32;
        let mut sum_hardening = 0.0_f32;
        let mut kinetic_energy = 0.0_f32;

        for p in &self.particles {
            let v_sq = vec3_len_sq(p.velocity);
            max_speed = max_speed.max(v_sq.sqrt());
            let j = mat3_det(p.deformation_f);
            sum_j += j;
            min_j = min_j.min(j);
            max_j = max_j.max(j);
            sum_abs_p += p.mixed_pressure.abs();
            let h = (self.config.hardening_coeff * (1.0 - p.plastic_j))
                .clamp(-4.0, 4.0)
                .exp();
            sum_hardening += h;
            kinetic_energy += 0.5 * p.mass * v_sq;
        }

        let inv_n = 1.0 / self.particles.len() as f32;
        self.last_metrics = MixedMpmMetrics {
            substeps,
            max_speed,
            mean_j: sum_j * inv_n,
            min_j,
            max_j,
            mean_abs_mixed_pressure: sum_abs_p * inv_n,
            snow_hardening_mean: sum_hardening * inv_n,
            kinetic_energy,
            boundary_contacts: total_contacts,
        };

        impulse_map.into_values().collect()
    }

    fn substep(
        &mut self,
        dt: f32,
        bodies: &[RigidBodyProxy],
        impulse_map: &mut BTreeMap<u64, RigidBodyImpulse>,
    ) -> usize {
        self.grid.fill(GridNode::ZERO);

        let dx = self.config.cell_size;
        let inv_dx = self.inv_dx;
        let d_inv = 4.0 * inv_dx * inv_dx;
        let [nx, ny, nz] = self.config.grid_dims;
        let origin = self.config.grid_origin;

        // 1. P2G transfer with MLS-MPM affine stress-flux + Mixed-MPM dual pressure term.
        for p in &self.particles {
            let rel = vec3_sub(p.position, origin);
            let gx_f = rel[0] * inv_dx;
            let gy_f = rel[1] * inv_dx;
            let gz_f = rel[2] * inv_dx;

            let base_x = (gx_f - 0.5).floor() as i32;
            let base_y = (gy_f - 0.5).floor() as i32;
            let base_z = (gz_f - 0.5).floor() as i32;

            let fx = [
                gx_f - base_x as f32,
                gy_f - base_y as f32,
                gz_f - base_z as f32,
            ];
            let wx = quadratic_bspline_weights(fx[0]);
            let wy = quadratic_bspline_weights(fx[1]);
            let wz = quadratic_bspline_weights(fx[2]);

            let (dev_stress, vol_pressure) = self.particle_stress(p);
            // Total mixed Cauchy-like stress matrix scaled for MLS-MPM P2G:
            // stress_term = -dt * D_p^-1 * V_p * (dev_stress + (vol_pressure + mixed_pressure) * I)
            let p_total = vol_pressure + p.mixed_pressure;
            let mut mixed_stress = dev_stress;
            mixed_stress[0][0] += p_total;
            mixed_stress[1][1] += p_total;
            mixed_stress[2][2] += p_total;

            let stress_scale = -dt * d_inv * p.rest_volume;
            let affine = mat3_add(
                mat3_scale(mixed_stress, stress_scale),
                mat3_scale(p.affine_c, p.mass),
            );

            for (oz, &w_z) in wz.iter().enumerate() {
                let iz = base_z + oz as i32;
                if iz < 0 || iz >= nz as i32 {
                    continue;
                }
                for (oy, &w_y) in wy.iter().enumerate() {
                    let iy = base_y + oy as i32;
                    if iy < 0 || iy >= ny as i32 {
                        continue;
                    }
                    for (ox, &w_x) in wx.iter().enumerate() {
                        let ix = base_x + ox as i32;
                        if ix < 0 || ix >= nx as i32 {
                            continue;
                        }
                        let weight = w_x * w_y * w_z;
                        let node_pos = [
                            origin[0] + ix as f32 * dx,
                            origin[1] + iy as f32 * dx,
                            origin[2] + iz as f32 * dx,
                        ];
                        let dpos = vec3_sub(node_pos, p.position);
                        let mom_add = vec3_scale(
                            vec3_add(vec3_scale(p.velocity, p.mass), mat3_mul_vec(affine, dpos)),
                            weight,
                        );
                        let idx = Self::grid_index(ix as usize, iy as usize, iz as usize, nx, ny);
                        let node = &mut self.grid[idx];
                        node.mass += weight * p.mass;
                        node.momentum = vec3_add(node.momentum, mom_add);
                        node.pressure += weight * p.mass * p.mixed_pressure;
                    }
                }
            }
        }

        // 2. Grid momentum -> velocity, gravity, mixed compatibility smoothing, & boundaries.
        let mut contacts = 0usize;
        let pad = 2usize.min(nx / 2).min(ny / 2).min(nz / 2);

        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let idx = Self::grid_index(ix, iy, iz, nx, ny);
                    let mass = self.grid[idx].mass;
                    if mass <= 1e-8 {
                        continue;
                    }
                    let mut vel = vec3_add(
                        vec3_scale(self.grid[idx].momentum, 1.0 / mass),
                        vec3_scale(self.config.gravity, dt),
                    );
                    self.grid[idx].pressure /= mass;

                    let node_pos = [
                        origin[0] + ix as f32 * dx,
                        origin[1] + iy as f32 * dx,
                        origin[2] + iz as f32 * dx,
                    ];

                    // Rigid-body grid coupling.
                    for body in bodies {
                        let (dist, normal) = body.shape.signed_distance_and_normal(
                            body.position,
                            body.rotation,
                            node_pos,
                        );
                        if dist < dx * 0.5 {
                            contacts += 1;
                            let body_vel = body.point_velocity(node_pos);
                            let rel_v = vec3_sub(vel, body_vel);
                            let vn = vec3_dot(rel_v, normal);
                            if vn < 0.0 {
                                let old_vel = vel;
                                let vt = vec3_sub(rel_v, vec3_scale(normal, vn));
                                let damped_vt =
                                    vec3_scale(vt, (1.0 - self.config.boundary_friction).max(0.0));
                                vel = vec3_add(body_vel, damped_vt);
                                if body.is_dynamic {
                                    let dv = vec3_sub(vel, old_vel);
                                    let impulse = vec3_scale(dv, -mass);
                                    let lever = vec3_sub(node_pos, body.position);
                                    let entry = impulse_map.entry(body.id).or_insert_with(|| {
                                        RigidBodyImpulse {
                                            body_id: body.id,
                                            ..RigidBodyImpulse::default()
                                        }
                                    });
                                    entry.linear_impulse = vec3_add(entry.linear_impulse, impulse);
                                    entry.angular_impulse =
                                        vec3_add(entry.angular_impulse, vec3_cross(lever, impulse));
                                    entry.submerged_particles += 1;
                                }
                            }
                        }
                    }

                    // Domain wall boundary conditions (slip/friction).
                    if ix < pad && vel[0] < 0.0 {
                        vel[0] = 0.0;
                        contacts += 1;
                    }
                    if ix >= nx - pad && vel[0] > 0.0 {
                        vel[0] = 0.0;
                        contacts += 1;
                    }
                    if iy < pad && vel[1] < 0.0 {
                        vel[1] = 0.0;
                        vel[0] *= 1.0 - self.config.boundary_friction;
                        vel[2] *= 1.0 - self.config.boundary_friction;
                        contacts += 1;
                    }
                    if iy >= ny - pad && vel[1] > 0.0 {
                        vel[1] = 0.0;
                        contacts += 1;
                    }
                    if iz < pad && vel[2] < 0.0 {
                        vel[2] = 0.0;
                        contacts += 1;
                    }
                    if iz >= nz - pad && vel[2] > 0.0 {
                        vel[2] = 0.0;
                        contacts += 1;
                    }

                    self.grid[idx].momentum = vec3_clamp_len(vel, self.config.max_speed);
                }
            }
        }

        // 2b. Mixed-MPM grid pressure-velocity compatibility pass (Daviet SIGGRAPH 2026 style).
        let relax = self.config.mixed_pressure_relaxation.clamp(0.0, 0.5);
        if relax > 0.0 && self.config.mixed_iterations > 0 && nx > 2 && ny > 2 && nz > 2 {
            for _ in 0..self.config.mixed_iterations {
                for iz in 1..nz - 1 {
                    for iy in 1..ny - 1 {
                        for ix in 1..nx - 1 {
                            let idx = Self::grid_index(ix, iy, iz, nx, ny);
                            if self.grid[idx].mass <= 1e-8 {
                                continue;
                            }
                            let vx_p =
                                self.grid[Self::grid_index(ix + 1, iy, iz, nx, ny)].momentum[0];
                            let vx_m =
                                self.grid[Self::grid_index(ix - 1, iy, iz, nx, ny)].momentum[0];
                            let vy_p =
                                self.grid[Self::grid_index(ix, iy + 1, iz, nx, ny)].momentum[1];
                            let vy_m =
                                self.grid[Self::grid_index(ix, iy - 1, iz, nx, ny)].momentum[1];
                            let vz_p =
                                self.grid[Self::grid_index(ix, iy, iz + 1, nx, ny)].momentum[2];
                            let vz_m =
                                self.grid[Self::grid_index(ix, iy, iz - 1, nx, ny)].momentum[2];
                            let div =
                                ((vx_p - vx_m) + (vy_p - vy_m) + (vz_p - vz_m)) * 0.5 * inv_dx;
                            // Soft stabilization opposing extreme local divergence (Cauchy stress sign: negative in compression).
                            let dp = relax * self.config.fluid_stiffness * div * dt;
                            self.grid[idx].pressure =
                                (self.grid[idx].pressure + dp).clamp(-1.0e5, 1.0e5);
                        }
                    }
                }
            }
        }

        // 3. G2P transfer, dual mixed-pressure update, deformation gradient & yield projection.
        let dmin = [
            origin[0] + pad as f32 * dx,
            origin[1] + pad as f32 * dx,
            origin[2] + pad as f32 * dx,
        ];
        let dmax = [
            origin[0] + (nx - pad - 1).max(pad) as f32 * dx,
            origin[1] + (ny - pad - 1).max(pad) as f32 * dx,
            origin[2] + (nz - pad - 1).max(pad) as f32 * dx,
        ];

        for p in &mut self.particles {
            let rel = vec3_sub(p.position, origin);
            let gx_f = rel[0] * inv_dx;
            let gy_f = rel[1] * inv_dx;
            let gz_f = rel[2] * inv_dx;

            let base_x = (gx_f - 0.5).floor() as i32;
            let base_y = (gy_f - 0.5).floor() as i32;
            let base_z = (gz_f - 0.5).floor() as i32;

            let fx = [
                gx_f - base_x as f32,
                gy_f - base_y as f32,
                gz_f - base_z as f32,
            ];
            let wx = quadratic_bspline_weights(fx[0]);
            let wy = quadratic_bspline_weights(fx[1]);
            let wz = quadratic_bspline_weights(fx[2]);

            let mut new_v = [0.0_f32; 3];
            let mut new_c = MAT3_ZERO;
            let mut grid_pressure = 0.0_f32;
            let mut w_sum = 0.0_f32;

            for (oz, &w_z) in wz.iter().enumerate() {
                let iz = base_z + oz as i32;
                if iz < 0 || iz >= nz as i32 {
                    continue;
                }
                for (oy, &w_y) in wy.iter().enumerate() {
                    let iy = base_y + oy as i32;
                    if iy < 0 || iy >= ny as i32 {
                        continue;
                    }
                    for (ox, &w_x) in wx.iter().enumerate() {
                        let ix = base_x + ox as i32;
                        if ix < 0 || ix >= nx as i32 {
                            continue;
                        }
                        let weight = w_x * w_y * w_z;
                        let idx = Self::grid_index(ix as usize, iy as usize, iz as usize, nx, ny);
                        let node_v = self.grid[idx].momentum;
                        let node_pos = [
                            origin[0] + ix as f32 * dx,
                            origin[1] + iy as f32 * dx,
                            origin[2] + iz as f32 * dx,
                        ];
                        let dpos = vec3_sub(node_pos, p.position);
                        new_v = vec3_add(new_v, vec3_scale(node_v, weight));
                        grid_pressure += weight * self.grid[idx].pressure;
                        w_sum += weight;
                        let outer = mat3_outer(node_v, dpos);
                        new_c = mat3_add(new_c, mat3_scale(outer, weight * d_inv));
                    }
                }
            }

            p.velocity = vec3_clamp_len(new_v, self.config.max_speed);
            p.affine_c = new_c;
            p.position = vec3_add(p.position, vec3_scale(p.velocity, dt));

            // Keep particles inside safe grid bounds so stencil indices stay valid.
            for axis in 0..3 {
                if p.position[axis] < dmin[axis] {
                    p.position[axis] = dmin[axis];
                    if p.velocity[axis] < 0.0 {
                        p.velocity[axis] = 0.0;
                    }
                } else if p.position[axis] > dmax[axis] {
                    p.position[axis] = dmax[axis];
                    if p.velocity[axis] > 0.0 {
                        p.velocity[axis] = 0.0;
                    }
                }
            }

            // Dual mixed pressure update blending local divergence and filtered grid pressure.
            // Cauchy stress sign convention: negative pressure opposes compression (div_v < 0).
            let div_v = new_c[0][0] + new_c[1][1] + new_c[2][2];
            let filtered_p = if w_sum > 1e-6 {
                grid_pressure / w_sum
            } else {
                p.mixed_pressure
            };
            let dual_step = relax * self.config.fluid_stiffness * div_v * dt;
            p.mixed_pressure =
                (0.5 * p.mixed_pressure + 0.5 * filtered_p + dual_step).clamp(-1.0e5, 1.0e5);

            // Update deformation gradient F <- (I + dt * C) * F and apply constitutive yield.
            let grad_u = mat3_add(MAT3_IDENTITY, mat3_scale(new_c, dt));
            let f_trial = mat3_mul(grad_u, p.deformation_f);
            Self::project_deformation(
                &self.config,
                f_trial,
                &mut p.deformation_f,
                &mut p.plastic_j,
            );
        }

        contacts
    }

    fn particle_stress(&self, p: &MixedMpmParticle) -> (Mat3, f32) {
        let j = mat3_det(p.deformation_f).clamp(0.15, 5.0);
        match self.config.mode {
            MixedMpmMaterialMode::Fluid => {
                // Weakly compressible Tait EOS pressure + viscous deviatoric shear stress.
                let gamma = 7.0_f32;
                let eos_p = self.config.fluid_stiffness * (j.powf(-gamma) - 1.0).clamp(-2.0, 20.0);
                let sym_c = mat3_scale(mat3_add(p.affine_c, mat3_transpose(p.affine_c)), 0.5);
                let dev_stress = mat3_scale(sym_c, 2.0 * self.config.fluid_viscosity);
                (dev_stress, -eos_p)
            }
            MixedMpmMaterialMode::Snow
            | MixedMpmMaterialMode::Elastoplastic
            | MixedMpmMaterialMode::Granular => {
                let (mu0, lambda0) = self.config.lame_parameters();
                let hardening = match self.config.mode {
                    MixedMpmMaterialMode::Snow => (self.config.hardening_coeff
                        * (1.0 - p.plastic_j))
                        .clamp(-4.0, 4.0)
                        .exp(),
                    _ => 1.0,
                };
                let mu = mu0 * hardening;
                let lambda = lambda0 * hardening;
                let (u, _sigma, v) = svd_3x3(p.deformation_f);
                let r = mat3_mul(u, mat3_transpose(v));
                let f_minus_r = mat3_sub(p.deformation_f, r);
                let dev_stress = mat3_scale(
                    mat3_mul(f_minus_r, mat3_transpose(p.deformation_f)),
                    2.0 * mu,
                );
                let vol_pressure = lambda * (j - 1.0) * j;
                (dev_stress, vol_pressure)
            }
        }
    }

    fn project_deformation(
        config: &MixedMpmConfig,
        f_trial: Mat3,
        f_out: &mut Mat3,
        plastic_j: &mut f32,
    ) {
        match config.mode {
            MixedMpmMaterialMode::Fluid => {
                let j_new = mat3_det(f_trial).clamp(0.4, 2.5);
                let iso = j_new.cbrt();
                *f_out = [[iso, 0.0, 0.0], [0.0, iso, 0.0], [0.0, 0.0, iso]];
                *plastic_j = 1.0;
            }
            MixedMpmMaterialMode::Snow => {
                let (u, mut sigma, v) = svd_3x3(f_trial);
                let lo = (1.0 - config.critical_compression).max(0.25);
                let hi = 1.0 + config.critical_stretch;
                let mut jp_ratio = 1.0_f32;
                for s in &mut sigma {
                    let s_safe = s.clamp(0.1, 4.0);
                    let s_clamped = s_safe.clamp(lo, hi);
                    jp_ratio *= s_safe / s_clamped;
                    *s = s_clamped;
                }
                *plastic_j = (*plastic_j * jp_ratio).clamp(0.3, 3.0);
                *f_out = mat3_mul(mat3_mul(u, mat3_diag(sigma)), mat3_transpose(v));
            }
            MixedMpmMaterialMode::Elastoplastic => {
                let (u, mut sigma, v) = svd_3x3(f_trial);
                let lo = (1.0 - config.critical_compression.max(0.08)).max(0.25);
                let hi = 1.0 + config.critical_stretch.max(0.08);
                let mut jp_ratio = 1.0_f32;
                for s in &mut sigma {
                    let s_safe = s.clamp(0.1, 4.0);
                    let s_clamped = s_safe.clamp(lo, hi);
                    jp_ratio *= s_safe / s_clamped;
                    *s = s_clamped;
                }
                *plastic_j = (*plastic_j * jp_ratio).clamp(0.3, 3.0);
                *f_out = mat3_mul(mat3_mul(u, mat3_diag(sigma)), mat3_transpose(v));
            }
            MixedMpmMaterialMode::Granular => {
                // Drucker-Prager return mapping in logarithmic principal strain space.
                let (u, mut sigma, v) = svd_3x3(f_trial);
                let phi = config.friction_angle_deg.clamp(1.0, 60.0) * PI / 180.0;
                let sin_phi = phi.sin();
                let alpha_dp = (2.0_f32 / 3.0).sqrt() * (2.0 * sin_phi / (3.0 - sin_phi));

                let mut eps = [
                    sigma[0].clamp(0.15, 3.0).ln(),
                    sigma[1].clamp(0.15, 3.0).ln(),
                    sigma[2].clamp(0.15, 3.0).ln(),
                ];
                let trace = eps[0] + eps[1] + eps[2];
                if trace > 0.0 {
                    // Tension-free granular soil resets to stress-free identity.
                    eps = [0.0; 3];
                } else {
                    let mean = trace / 3.0;
                    let eps_hat = [eps[0] - mean, eps[1] - mean, eps[2] - mean];
                    let norm_hat = vec3_len_sq(eps_hat).sqrt();
                    let (mu, lambda) = config.lame_parameters();
                    let delta_gamma = norm_hat
                        + (3.0 * lambda + 2.0 * mu) / (2.0 * mu).max(1e-6) * trace * alpha_dp;
                    if delta_gamma > 0.0 && norm_hat > 1e-6 {
                        let scale = 1.0 - (delta_gamma / norm_hat).min(1.0);
                        eps = [
                            mean + eps_hat[0] * scale,
                            mean + eps_hat[1] * scale,
                            mean + eps_hat[2] * scale,
                        ];
                    }
                }
                for (s, e) in sigma.iter_mut().zip(eps.iter()) {
                    *s = e.exp().clamp(0.4, 2.5);
                }
                *f_out = mat3_mul(mat3_mul(u, mat3_diag(sigma)), mat3_transpose(v));
                let det_old = mat3_det(f_trial).max(0.1);
                let det_new = mat3_det(*f_out).max(0.1);
                *plastic_j = (*plastic_j * det_old / det_new).clamp(0.3, 3.0);
            }
        }
    }

    #[inline]
    const fn grid_index(ix: usize, iy: usize, iz: usize, nx: usize, ny: usize) -> usize {
        (iz * ny + iy) * nx + ix
    }
}

#[inline]
fn quadratic_bspline_weights(fx: f32) -> [f32; 3] {
    let t0 = 1.5 - fx;
    let t1 = fx - 1.0;
    let t2 = fx - 0.5;
    [0.5 * t0 * t0, 0.75 - t1 * t1, 0.5 * t2 * t2]
}

#[inline]
fn mat3_diag(s: [f32; 3]) -> Mat3 {
    [[s[0], 0.0, 0.0], [0.0, s[1], 0.0], [0.0, 0.0, s[2]]]
}

#[inline]
fn mat3_transpose(a: Mat3) -> Mat3 {
    [
        [a[0][0], a[1][0], a[2][0]],
        [a[0][1], a[1][1], a[2][1]],
        [a[0][2], a[1][2], a[2][2]],
    ]
}

#[inline]
fn mat3_add(a: Mat3, b: Mat3) -> Mat3 {
    [
        [a[0][0] + b[0][0], a[0][1] + b[0][1], a[0][2] + b[0][2]],
        [a[1][0] + b[1][0], a[1][1] + b[1][1], a[1][2] + b[1][2]],
        [a[2][0] + b[2][0], a[2][1] + b[2][1], a[2][2] + b[2][2]],
    ]
}

#[inline]
fn mat3_sub(a: Mat3, b: Mat3) -> Mat3 {
    [
        [a[0][0] - b[0][0], a[0][1] - b[0][1], a[0][2] - b[0][2]],
        [a[1][0] - b[1][0], a[1][1] - b[1][1], a[1][2] - b[1][2]],
        [a[2][0] - b[2][0], a[2][1] - b[2][1], a[2][2] - b[2][2]],
    ]
}

#[inline]
fn mat3_scale(a: Mat3, s: f32) -> Mat3 {
    [
        [a[0][0] * s, a[0][1] * s, a[0][2] * s],
        [a[1][0] * s, a[1][1] * s, a[1][2] * s],
        [a[2][0] * s, a[2][1] * s, a[2][2] * s],
    ]
}

#[inline]
fn mat3_outer(u: [f32; 3], v: [f32; 3]) -> Mat3 {
    [
        [u[0] * v[0], u[0] * v[1], u[0] * v[2]],
        [u[1] * v[0], u[1] * v[1], u[1] * v[2]],
        [u[2] * v[0], u[2] * v[1], u[2] * v[2]],
    ]
}

#[inline]
fn mat3_mul_vec(a: Mat3, v: [f32; 3]) -> [f32; 3] {
    [
        a[0][0] * v[0] + a[0][1] * v[1] + a[0][2] * v[2],
        a[1][0] * v[0] + a[1][1] * v[1] + a[1][2] * v[2],
        a[2][0] * v[0] + a[2][1] * v[1] + a[2][2] * v[2],
    ]
}

#[inline]
fn mat3_mul(a: Mat3, b: Mat3) -> Mat3 {
    let mut out = MAT3_ZERO;
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

#[inline]
fn mat3_det(a: Mat3) -> f32 {
    a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
        - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
}

/// Deterministic Jacobi-based 3x3 SVD returning `(U, [s0, s1, s2], V)` with `F = U * diag(s) * V^T`.
fn svd_3x3(f: Mat3) -> (Mat3, [f32; 3], Mat3) {
    let mut a = mat3_mul(mat3_transpose(f), f);
    let mut v = MAT3_IDENTITY;

    // 8 cyclic Jacobi sweeps yield machine-precision diagonalization for 3x3 symmetric matrices.
    for _ in 0..8 {
        for &(p, q) in &[(0, 1), (0, 2), (1, 2)] {
            let apq = a[p][q];
            if apq.abs() < 1e-10 {
                continue;
            }
            let app = a[p][p];
            let aqq = a[q][q];
            let tau = (aqq - app) / (2.0 * apq);
            let t = if tau >= 0.0 {
                1.0 / (tau + (1.0 + tau * tau).sqrt())
            } else {
                -1.0 / (-tau + (1.0 + tau * tau).sqrt())
            };
            let c = 1.0 / (1.0 + t * t).sqrt();
            let s = t * c;

            // Update symmetric A = J^T A J.
            let off_r = 3 - p - q;
            let arp = a[off_r][p];
            let arq = a[off_r][q];
            let new_rp = c * arp - s * arq;
            let new_rq = s * arp + c * arq;
            a[off_r][p] = new_rp;
            a[p][off_r] = new_rp;
            a[off_r][q] = new_rq;
            a[q][off_r] = new_rq;
            a[p][p] = c * c * app - 2.0 * s * c * apq + s * s * aqq;
            a[q][q] = s * s * app + 2.0 * s * c * apq + c * c * aqq;
            a[p][q] = 0.0;
            a[q][p] = 0.0;

            // Accumulate eigenvectors V = V J.
            for row in &mut v {
                let vrp = row[p];
                let vrq = row[q];
                row[p] = c * vrp - s * vrq;
                row[q] = s * vrp + c * vrq;
            }
        }
    }

    let mut sigma = [
        a[0][0].max(0.0).sqrt(),
        a[1][1].max(0.0).sqrt(),
        a[2][2].max(0.0).sqrt(),
    ];
    let fv = mat3_mul(f, v);
    let mut u = MAT3_IDENTITY;

    for col in 0..3 {
        if sigma[col] > 1e-6 {
            let inv = 1.0 / sigma[col];
            for row in 0..3 {
                u[row][col] = fv[row][col] * inv;
            }
        } else {
            sigma[col] = 0.0;
        }
    }

    // Orthonormalize degenerate column if any singular value vanished.
    if sigma[0] <= 1e-6 || sigma[1] <= 1e-6 || sigma[2] <= 1e-6 {
        let mut c0 = [u[0][0], u[1][0], u[2][0]];
        let mut c1 = [u[0][1], u[1][1], u[2][1]];
        if vec3_len_sq(c0) < 1e-8 {
            c0 = [1.0, 0.0, 0.0];
        } else {
            let l = vec3_len_sq(c0).sqrt();
            c0 = vec3_scale(c0, 1.0 / l);
        }
        let proj = vec3_dot(c1, c0);
        c1 = vec3_sub(c1, vec3_scale(c0, proj));
        if vec3_len_sq(c1) < 1e-8 {
            let ref_v = if c0[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            c1 = vec3_cross(c0, ref_v);
        }
        c1 = vec3_scale(c1, 1.0 / vec3_len_sq(c1).sqrt().max(1e-6));
        let c2 = vec3_cross(c0, c1);
        u = [
            [c0[0], c1[0], c2[0]],
            [c0[1], c1[1], c2[1]],
            [c0[2], c1[2], c2[2]],
        ];
    }

    // Ensure proper rotations in SO(3): det(V) > 0 and det(U) > 0 so elastic clamping
    // never yields an inverted deformation gradient.
    if mat3_det(v) < 0.0 {
        for row in &mut v {
            row[2] = -row[2];
        }
        for row in &mut u {
            row[2] = -row[2];
        }
    }
    if mat3_det(u) < 0.0 {
        for row in &mut u {
            row[2] = -row[2];
        }
    }

    (u, sigma, v)
}
