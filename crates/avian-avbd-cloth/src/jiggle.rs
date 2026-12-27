//! Soft-tissue jiggle chains, volume-preserving cages, and engine-neutral
//! 6-DOF spring joint descriptors.
//!
//! Uses an unconditionally energy-decaying implicit Euler 2x2 harmonic update
//! at 120 Hz:
//!
//! `E_{n+1} - E_n = -0.5 k (dx)^2 - 0.5 m (dv)^2 - c h (v_{n+1})^2 <= 0`
//!
//! Combined with explicit angular cone clamps, stretch ratio clamps, and
//! automatic timestamp-gap resets (`> 100 ms`), chains remain free of energy
//! injection and hitch-induced explosions.

use bevy::ecs::component::Component;
use bevy::math::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use crate::{AvbdError, DEFAULT_FIXED_DT, MAX_TIMESTAMP_GAP_SECS};

/// Engine-neutral 6-DOF spring joint descriptor matching standard skeleton
/// secondary-motion imports without referencing any proprietary format or IP.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpringJoint6DofDescriptor {
    /// Human-readable joint label.
    pub name: String,
    /// Parent bone index in the host rig.
    pub parent_bone_index: u32,
    /// Child bone index in the host rig.
    pub child_bone_index: u32,
    /// Local anchor position relative to parent frame (meters).
    pub position: [f32; 3],
    /// Local rest Euler angles (XYZ order, radians).
    pub rotation_euler_xyz: [f32; 3],
    /// Minimum linear translation limits (meters).
    pub linear_limit_min: [f32; 3],
    /// Maximum linear translation limits (meters).
    pub linear_limit_max: [f32; 3],
    /// Minimum angular limits (radians).
    pub angular_limit_min: [f32; 3],
    /// Maximum angular limits (radians).
    pub angular_limit_max: [f32; 3],
    /// Linear spring stiffness per axis (N/m).
    pub linear_spring_stiffness: [f32; 3],
    /// Angular spring stiffness per axis (N*m/rad).
    pub angular_spring_stiffness: [f32; 3],
    /// Linear damping coefficient (N*s/m).
    pub linear_damping: f32,
    /// Angular damping coefficient (N*m*s/rad).
    pub angular_damping: f32,
    /// Effective body mass (kg).
    pub mass: f32,
    /// Gravity multiplier (`1.0` = full gravity, `0.0` = weightless).
    pub gravity_scale: f32,
}

impl SpringJoint6DofDescriptor {
    /// Validates descriptor invariants (finite values, ordered limits, valid mass).
    ///
    /// # Errors
    /// Returns [`AvbdError::InvalidParameter`] if any invariant is violated.
    pub fn validate(&self) -> Result<(), AvbdError> {
        if !self.mass.is_finite() || self.mass <= 0.0 {
            return Err(AvbdError::InvalidParameter {
                name: "mass",
                reason: "must be finite and positive".to_owned(),
            });
        }
        if !self.linear_damping.is_finite() || self.linear_damping < 0.0 {
            return Err(AvbdError::InvalidParameter {
                name: "linear_damping",
                reason: "must be finite and non-negative".to_owned(),
            });
        }
        if !self.angular_damping.is_finite() || self.angular_damping < 0.0 {
            return Err(AvbdError::InvalidParameter {
                name: "angular_damping",
                reason: "must be finite and non-negative".to_owned(),
            });
        }
        for axis in 0..3 {
            if !self.linear_limit_min[axis].is_finite()
                || !self.linear_limit_max[axis].is_finite()
                || self.linear_limit_min[axis] > self.linear_limit_max[axis]
            {
                return Err(AvbdError::InvalidParameter {
                    name: "linear_limit",
                    reason: format!("invalid bounds on axis {axis}"),
                });
            }
            if !self.angular_limit_min[axis].is_finite()
                || !self.angular_limit_max[axis].is_finite()
                || self.angular_limit_min[axis] > self.angular_limit_max[axis]
            {
                return Err(AvbdError::InvalidParameter {
                    name: "angular_limit",
                    reason: format!("invalid bounds on axis {axis}"),
                });
            }
            if !self.linear_spring_stiffness[axis].is_finite()
                || self.linear_spring_stiffness[axis] < 0.0
            {
                return Err(AvbdError::InvalidParameter {
                    name: "linear_spring_stiffness",
                    reason: format!("must be finite and non-negative on axis {axis}"),
                });
            }
            if !self.angular_spring_stiffness[axis].is_finite()
                || self.angular_spring_stiffness[axis] < 0.0
            {
                return Err(AvbdError::InvalidParameter {
                    name: "angular_spring_stiffness",
                    reason: format!("must be finite and non-negative on axis {axis}"),
                });
            }
        }
        Ok(())
    }
}

/// Single node inside a [`SoftTissueJiggleChain`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SoftTissueNode {
    /// Current world-space position.
    pub position: Vec3,
    /// Rest offset relative to the chain's root transform (or parent node).
    pub rest_local_offset: Vec3,
    /// Linear velocity (m/s).
    pub velocity: Vec3,
    /// Angular displacement around local rest orientation (radians).
    pub angular_offset: Vec3,
    /// Angular velocity (rad/s).
    pub angular_velocity: Vec3,
    /// Rest segment length to parent/root (meters).
    pub rest_length: f32,
    /// Node mass (kg).
    pub mass: f32,
    /// Rotational inertia proxy (kg*m^2).
    pub inertia: f32,
    /// Maximum allowed stretch ratio relative to `rest_length`.
    pub max_stretch_ratio: f32,
    /// Maximum allowed angular deflection magnitude (radians).
    pub max_angle_rad: f32,
}

impl SoftTissueNode {
    /// Creates a node initialized at rest relative to `rest_local_offset`.
    #[must_use]
    pub fn new(rest_local_offset: Vec3, root_world: Vec3, mass: f32) -> Self {
        let rest_length = rest_local_offset.length().max(1e-4);
        Self {
            position: root_world + rest_local_offset,
            rest_local_offset,
            velocity: Vec3::ZERO,
            angular_offset: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            rest_length,
            mass: mass.max(1e-4),
            inertia: (mass * rest_length * rest_length).max(1e-5),
            max_stretch_ratio: 1.25,
            max_angle_rad: 0.65,
        }
    }
}

/// Tetrahedral volume constraint inside a [`SoftTissueCage`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VolumeTetrahedron {
    /// Four node indices forming the tetrahedron.
    pub indices: [usize; 4],
    /// Rest signed volume (m^3).
    pub rest_volume: f32,
}

/// Volume-preserving soft-tissue cage acting over nodes in a jiggle chain.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SoftTissueCage {
    /// Tetrahedral elements whose signed volume is preserved.
    pub tetrahedra: Vec<VolumeTetrahedron>,
    /// Compliance stiffness weight `[0.0, 1.0]` per projection pass.
    pub stiffness: f32,
}

impl SoftTissueCage {
    /// Computes signed volume of tetrahedron `(a, b, c, d)`.
    #[must_use]
    pub fn signed_volume(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f32 {
        (b - a).cross(c - a).dot(d - a) / 6.0
    }

    /// Projects node positions toward rest tetrahedral volumes while respecting
    /// finite guards.
    pub fn preserve_volume(&self, nodes: &mut [SoftTissueNode]) {
        let w = self.stiffness.clamp(0.0, 1.0);
        if w <= 0.0 {
            return;
        }
        for tet in &self.tetrahedra {
            let [i0, i1, i2, i3] = tet.indices;
            if i0 >= nodes.len() || i1 >= nodes.len() || i2 >= nodes.len() || i3 >= nodes.len() {
                continue;
            }
            let p0 = nodes[i0].position;
            let p1 = nodes[i1].position;
            let p2 = nodes[i2].position;
            let p3 = nodes[i3].position;

            let vol = Self::signed_volume(p0, p1, p2, p3);
            let c = vol - tet.rest_volume;
            if c.abs() < 1e-10 {
                continue;
            }

            let g1 = (p2 - p0).cross(p3 - p0) / 6.0;
            let g2 = (p3 - p0).cross(p1 - p0) / 6.0;
            let g3 = (p1 - p0).cross(p2 - p0) / 6.0;
            let g0 = -(g1 + g2 + g3);

            let denom = g0.length_squared()
                + g1.length_squared()
                + g2.length_squared()
                + g3.length_squared();
            if denom < 1e-12 || !denom.is_finite() {
                continue;
            }
            let lambda = -w * c / denom;
            nodes[i0].position += g0 * lambda;
            nodes[i1].position += g1 * lambda;
            nodes[i2].position += g2 * lambda;
            nodes[i3].position += g3 * lambda;
        }
    }
}

/// Energy-conserving 120 Hz damped angular/positional soft-tissue jiggle chain.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoftTissueJiggleChain {
    /// Human-readable chain label.
    pub label: String,
    /// Anchor root world position.
    pub root_position: Vec3,
    /// Anchor root world orientation.
    pub root_rotation: Quat,
    /// Simulated chain nodes.
    pub nodes: Vec<SoftTissueNode>,
    /// Optional volume-preserving soft-tissue cage.
    pub cage: Option<SoftTissueCage>,
    /// Linear spring stiffness (N/m).
    pub linear_stiffness: f32,
    /// Linear viscous damping (N*s/m).
    pub linear_damping: f32,
    /// Angular spring stiffness (N*m/rad).
    pub angular_stiffness: f32,
    /// Angular viscous damping (N*m*s/rad).
    pub angular_damping: f32,
    /// External gravity vector (m/s^2; set `Vec3::ZERO` for zero-bias rest energy tests).
    pub gravity: Vec3,
    /// Fixed internal substep duration (defaults to `1/120` s).
    pub fixed_dt: f32,
    /// Maximum timestamp gap allowed before resetting to rest (defaults to `0.1` s).
    pub max_timestamp_gap_secs: f32,
    /// Accumulated fractional time awaiting fixed substeps.
    accumulator: f32,
    /// Number of timestamp-gap safety resets triggered.
    pub reset_count: u64,
}

impl SoftTissueJiggleChain {
    /// Constructs a chain with `node_count` nodes hanging along `step_offset`.
    #[must_use]
    pub fn linear_chain(
        label: impl Into<String>,
        root_position: Vec3,
        step_offset: Vec3,
        node_count: usize,
        node_mass: f32,
    ) -> Self {
        let nodes = (1..=node_count)
            .map(|i| SoftTissueNode::new(step_offset * i as f32, root_position, node_mass))
            .collect();
        Self {
            label: label.into(),
            root_position,
            root_rotation: Quat::IDENTITY,
            nodes,
            cage: None,
            linear_stiffness: 180.0,
            linear_damping: 3.5,
            angular_stiffness: 120.0,
            angular_damping: 2.5,
            gravity: Vec3::ZERO,
            fixed_dt: DEFAULT_FIXED_DT,
            max_timestamp_gap_secs: MAX_TIMESTAMP_GAP_SECS,
            accumulator: 0.0,
            reset_count: 0,
        }
    }

    /// Resets all nodes instantaneously to their rest pose with zero velocity.
    pub fn reset_to_rest(&mut self) {
        let rot = self.root_rotation.normalize_or_identity();
        for node in &mut self.nodes {
            node.position = self.root_position + rot * node.rest_local_offset;
            node.velocity = Vec3::ZERO;
            node.angular_offset = Vec3::ZERO;
            node.angular_velocity = Vec3::ZERO;
        }
        self.accumulator = 0.0;
        self.reset_count += 1;
    }

    /// Applies an instantaneous linear velocity impulse (m/s) to a node.
    pub fn apply_velocity_impulse(&mut self, node_index: usize, impulse_velocity: Vec3) {
        if let Some(node) = self.nodes.get_mut(node_index)
            && impulse_velocity.is_finite()
        {
            node.velocity += impulse_velocity;
        }
    }

    /// Advances the chain by `dt` seconds using fixed 120 Hz implicit Euler substeps.
    ///
    /// Automatically triggers [`Self::reset_to_rest`] if `dt > max_timestamp_gap_secs`
    /// (default `100 ms`), negative, or non-finite. Returns `true` if a safety reset occurred.
    pub fn step(&mut self, dt: f32) -> bool {
        if !dt.is_finite() || dt < 0.0 || dt > self.max_timestamp_gap_secs {
            self.reset_to_rest();
            return true;
        }
        let h = self.fixed_dt.max(1e-4);
        self.accumulator += dt;
        while self.accumulator >= h {
            self.step_fixed(h);
            self.accumulator -= h;
        }
        false
    }

    /// Runs a single exact fixed-timestep update (`h` seconds).
    pub fn step_fixed(&mut self, h: f32) {
        if !h.is_finite() || h <= 0.0 {
            return;
        }
        let rot = self.root_rotation.normalize_or_identity();
        let k_lin = self.linear_stiffness.max(0.0);
        let c_lin = self.linear_damping.max(0.0);
        let k_ang = self.angular_stiffness.max(0.0);
        let c_ang = self.angular_damping.max(0.0);

        for node in &mut self.nodes {
            let rest_world = self.root_position + rot * node.rest_local_offset;
            let disp = node.position - rest_world;
            let m = node.mass.max(1e-5);

            // Unconditionally energy-decaying implicit Euler 2x2 update:
            //   x' - h v' = x
            //   (h k / m) x' + (1 + h c / m) v' = v + h g
            let (next_disp, next_vel) =
                implicit_oscillator_vec3(disp, node.velocity, self.gravity, k_lin, c_lin, m, h);
            node.position = rest_world + next_disp;
            node.velocity = next_vel;

            // Angular spring update.
            let inertia = node.inertia.max(1e-5);
            let (next_ang, next_ang_vel) = implicit_oscillator_vec3(
                node.angular_offset,
                node.angular_velocity,
                Vec3::ZERO,
                k_ang,
                c_ang,
                inertia,
                h,
            );
            node.angular_offset = next_ang;
            node.angular_velocity = next_ang_vel;

            // Stretch ratio clamp relative to root.
            let from_root = node.position - self.root_position;
            let dist = from_root.length();
            let max_dist = node.rest_length * node.max_stretch_ratio.max(1.0);
            if dist > max_dist && dist > 1e-6 {
                let dir = from_root / dist;
                node.position = self.root_position + dir * max_dist;
                // Remove outward radial velocity component when clamped.
                let v_rad = node.velocity.dot(dir);
                if v_rad > 0.0 {
                    node.velocity -= dir * v_rad;
                }
            }

            // Angular deflection magnitude clamp.
            let ang_mag = node.angular_offset.length();
            let max_ang = node.max_angle_rad.max(0.0);
            if ang_mag > max_ang && ang_mag > 1e-6 {
                let axis = node.angular_offset / ang_mag;
                node.angular_offset = axis * max_ang;
                let av_rad = node.angular_velocity.dot(axis);
                if av_rad > 0.0 {
                    node.angular_velocity -= axis * av_rad;
                }
            }

            // Guard against non-finite state.
            if !node.position.is_finite() || !node.velocity.is_finite() {
                node.position = rest_world;
                node.velocity = Vec3::ZERO;
            }
            if !node.angular_offset.is_finite() || !node.angular_velocity.is_finite() {
                node.angular_offset = Vec3::ZERO;
                node.angular_velocity = Vec3::ZERO;
            }
        }

        if let Some(cage) = &self.cage {
            cage.preserve_volume(&mut self.nodes);
        }
    }

    /// Computes total discrete mechanical energy (kinetic + linear/angular potential).
    #[must_use]
    pub fn total_mechanical_energy(&self) -> f32 {
        let rot = self.root_rotation.normalize_or_identity();
        let mut energy = 0.0_f32;
        for node in &self.nodes {
            let rest_world = self.root_position + rot * node.rest_local_offset;
            let disp = node.position - rest_world;
            let lin_k = 0.5 * node.mass * node.velocity.length_squared();
            let lin_p = 0.5 * self.linear_stiffness * disp.length_squared();
            let ang_k = 0.5 * node.inertia * node.angular_velocity.length_squared();
            let ang_p = 0.5 * self.angular_stiffness * node.angular_offset.length_squared();
            energy += lin_k + lin_p + ang_k + ang_p;
        }
        energy
    }
}

/// Solves one implicit Euler step for a 3D isotropic damped harmonic oscillator.
#[inline]
fn implicit_oscillator_vec3(
    x: Vec3,
    v: Vec3,
    accel_ext: Vec3,
    stiffness: f32,
    damping: f32,
    mass: f32,
    h: f32,
) -> (Vec3, Vec3) {
    let inv_m = 1.0 / mass;
    let a = 1.0 + h * damping * inv_m;
    let b = h * stiffness * inv_m;
    let det = a + h * b;
    let inv_det = 1.0 / det;
    let rhs_v = v + accel_ext * h;
    let next_x = (x * a + rhs_v * h) * inv_det;
    let next_v = (rhs_v - x * b) * inv_det;
    (next_x, next_v)
}

trait QuatNormalizeExt {
    fn normalize_or_identity(self) -> Quat;
}

impl QuatNormalizeExt for Quat {
    #[inline]
    fn normalize_or_identity(self) -> Quat {
        if self.is_finite() && self.length_squared() > 1e-12 {
            self.normalize()
        } else {
            Quat::IDENTITY
        }
    }
}
