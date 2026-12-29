//! Two-way wet-cloth coupling between cloth vertex proxies and DFSPH / Mixed-MPM
//! fluid and snow particles.
//!
//! Computes per-vertex wetness in `[0.0, 1.0]`, capillary edge wicking, gravity
//! drainage and evaporation, added water mass, hydrodynamic/capillary drag, and
//! equal-and-opposite feedback impulses on fluid/snow particles. Exports a packed
//! [`ClothWetnessBuffer`] suitable for WGSL `@if(WET_CLOTH)` darkening passes.

use serde::{Deserialize, Serialize};

use crate::spatial_hash::{SpatialHashConfig, SpatialHashGrid};
use crate::{
    FluidSimError, check_non_negative_finite, check_positive_finite, vec3_clamp_len, vec3_dot,
    vec3_len, vec3_scale, vec3_sub,
};

/// WGSL binding contract documentation for downstream `@if(WET_CLOTH)` shaders.
pub const WET_CLOTH_SHADER_CONTRACT: &str = r#"// @if(WET_CLOTH)
// Bindings expected by cloth darkening / roughness modulation passes:
//   binding(0): var<storage, read> cloth_wetness: array<f32>; // clamped [0.0, 1.0]
//   binding(1): var<uniform> wet_params: WetClothParams {
//       darkening_strength: f32,
//       roughness_drop: f32,
//       vertex_count: u32,
//       _pad: u32,
//   };
// Albedo darkening: base_color *= mix(1.0, 1.0 - wet_params.darkening_strength, wetness);
// Roughness drop:   roughness   = max(0.04, roughness - wet_params.roughness_drop * wetness);
"#;

/// Configuration for [`WetClothCoupler`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WetClothConfig {
    /// Sampling radius around each cloth vertex proxy in meters.
    pub interaction_radius: f32,
    /// Rate at which liquid fluid contact increases wetness (`1/s` per full contact).
    pub absorption_rate: f32,
    /// Rate at which snow/granular contact increases wetness (typically lower than liquid).
    pub snow_melt_rate: f32,
    /// Gravity-driven drainage rate (`1/s`).
    pub drainage_rate: f32,
    /// Ambient evaporation rate (`1/s`).
    pub evaporation_rate: f32,
    /// Maximum added water mass per vertex at `wetness == 1.0` (kilograms).
    pub max_water_mass_per_vertex: f32,
    /// Hydrodynamic and capillary drag gain per unit wetness (`kg/s`).
    pub drag_coefficient: f32,
    /// Capillary wicking diffusion rate across connected cloth edges (`1/s`).
    pub capillary_diffusion_rate: f32,
    /// Momentum-feedback gain applied back onto contacting fluid/snow particles.
    pub fluid_push_gain: f32,
    /// Albedo darkening factor exported to [`ClothWetnessBuffer`].
    pub darkening_strength: f32,
    /// Roughness reduction hint exported to [`ClothWetnessBuffer`].
    pub roughness_drop: f32,
    /// Maximum single-step impulse magnitude applied to a particle.
    pub max_fluid_impulse: f32,
}

impl Default for WetClothConfig {
    fn default() -> Self {
        Self {
            interaction_radius: 0.12,
            absorption_rate: 4.5,
            snow_melt_rate: 1.2,
            drainage_rate: 0.25,
            evaporation_rate: 0.04,
            max_water_mass_per_vertex: 0.035,
            drag_coefficient: 0.85,
            capillary_diffusion_rate: 1.2,
            fluid_push_gain: 0.35,
            darkening_strength: 0.42,
            roughness_drop: 0.35,
            max_fluid_impulse: 2.0,
        }
    }
}

impl WetClothConfig {
    /// Validates all wetness coupling parameters.
    pub fn validate(&self) -> Result<(), FluidSimError> {
        check_positive_finite("interaction_radius", self.interaction_radius)?;
        check_non_negative_finite("absorption_rate", self.absorption_rate)?;
        check_non_negative_finite("snow_melt_rate", self.snow_melt_rate)?;
        check_non_negative_finite("drainage_rate", self.drainage_rate)?;
        check_non_negative_finite("evaporation_rate", self.evaporation_rate)?;
        check_non_negative_finite("max_water_mass_per_vertex", self.max_water_mass_per_vertex)?;
        check_non_negative_finite("drag_coefficient", self.drag_coefficient)?;
        check_non_negative_finite("capillary_diffusion_rate", self.capillary_diffusion_rate)?;
        check_non_negative_finite("fluid_push_gain", self.fluid_push_gain)?;
        check_non_negative_finite("darkening_strength", self.darkening_strength)?;
        check_non_negative_finite("roughness_drop", self.roughness_drop)?;
        check_non_negative_finite("max_fluid_impulse", self.max_fluid_impulse)?;
        Ok(())
    }
}

/// Lightweight cloth vertex proxy used for fluid/snow coupling.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClothVertexProxy {
    /// World-space vertex position.
    pub position: [f32; 3],
    /// World-space vertex velocity.
    pub velocity: [f32; 3],
    /// Dry mass of this vertex in kilograms.
    pub dry_mass: f32,
    /// Unit surface normal (used to weight downward drainage along gravity).
    pub normal: [f32; 3],
}

/// Undirected edge linking two adjacent cloth vertices for capillary wicking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WetClothEdge {
    /// First vertex index.
    pub a: usize,
    /// Second vertex index.
    pub b: usize,
}

/// Per-vertex coupled wetness, mass, drag, and feedback state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WetClothState {
    /// Normalized wetness in `[0.0, 1.0]` per cloth vertex.
    pub wetness: Vec<f32>,
    /// Added absorbed water mass in kilograms per cloth vertex.
    pub added_water_mass: Vec<f32>,
    /// Combined effective mass (`dry_mass + added_water_mass`) per cloth vertex.
    pub effective_mass: Vec<f32>,
    /// Net hydrodynamic/capillary drag force `[fx, fy, fz]` acting on each cloth vertex.
    pub drag_forces: Vec<[f32; 3]>,
    /// Number of fluid/snow particle contacts recorded during the most recent step.
    pub last_contact_count: usize,
    /// Temporary scratch buffer for capillary diffusion (reused across steps).
    #[serde(skip)]
    diffusion_delta: Vec<f32>,
}

impl WetClothState {
    /// Allocates zero-initialized state for `vertex_count` cloth vertices.
    #[must_use]
    pub fn with_vertex_count(vertex_count: usize) -> Self {
        Self {
            wetness: vec![0.0; vertex_count],
            added_water_mass: vec![0.0; vertex_count],
            effective_mass: vec![0.0; vertex_count],
            drag_forces: vec![[0.0; 3]; vertex_count],
            last_contact_count: 0,
            diffusion_delta: vec![0.0; vertex_count],
        }
    }

    /// Resizes buffers in place to match `vertices`, preserving existing wetness where overlapping.
    pub fn sync_vertex_count(&mut self, vertices: &[ClothVertexProxy]) {
        let count = vertices.len();
        if self.wetness.len() != count {
            self.wetness.resize(count, 0.0);
            self.added_water_mass.resize(count, 0.0);
            self.effective_mass.resize(count, 0.0);
            self.drag_forces.resize(count, [0.0; 3]);
            self.diffusion_delta.resize(count, 0.0);
        }
    }

    /// Total absorbed water mass across all cloth vertices in kilograms.
    #[must_use]
    pub fn total_water_mass(&self) -> f32 {
        self.added_water_mass.iter().copied().sum()
    }

    /// Mean wetness across all cloth vertices (`0.0` when empty).
    #[must_use]
    pub fn mean_wetness(&self) -> f32 {
        if self.wetness.is_empty() {
            return 0.0;
        }
        self.wetness.iter().copied().sum::<f32>() / self.wetness.len() as f32
    }

    /// Maximum wetness across all cloth vertices (`0.0` when empty).
    #[must_use]
    pub fn max_wetness(&self) -> f32 {
        self.wetness.iter().copied().fold(0.0_f32, f32::max)
    }
}

/// GPU-ready wetness export buffer designed for `@if(WET_CLOTH)` shader darkening passes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClothWetnessBuffer {
    /// Per-vertex wetness strictly clamped to `[0.0, 1.0]`.
    pub wetness: Vec<f32>,
    /// Albedo darkening factor in `[0.0, 1.0]`.
    pub darkening_strength: f32,
    /// Specular roughness reduction when fully wet.
    pub roughness_drop: f32,
    /// Aggregate absorbed water mass in kilograms.
    pub total_water_mass: f32,
    /// Mean wetness across all vertices.
    pub mean_wetness: f32,
    /// Peak wetness across all vertices.
    pub max_wetness: f32,
    /// Number of exported vertices.
    pub vertex_count: u32,
}

impl ClothWetnessBuffer {
    /// Packs `self.wetness` as little-endian tightly packed `f32` bytes for `queue.write_buffer`.
    #[must_use]
    pub fn wgsl_buffer_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.wetness.len() * 4);
        for &w in &self.wetness {
            bytes.extend_from_slice(&w.clamp(0.0, 1.0).to_le_bytes());
        }
        bytes
    }

    /// Packs the 16-byte uniform parameter block (`WetClothParams`) as little-endian bytes.
    #[must_use]
    pub fn wgsl_params_bytes(&self) -> [u8; 16] {
        let mut out = [0u8; 16];
        out[0..4].copy_from_slice(&self.darkening_strength.to_le_bytes());
        out[4..8].copy_from_slice(&self.roughness_drop.to_le_bytes());
        out[8..12].copy_from_slice(&self.vertex_count.to_le_bytes());
        out[12..16].copy_from_slice(&0u32.to_le_bytes());
        out
    }

    /// Returns the WGSL contract comment header describing `@if(WET_CLOTH)` bindings.
    #[must_use]
    pub const fn shader_define_contract() -> &'static str {
        WET_CLOTH_SHADER_CONTRACT
    }
}

/// Spatial-hash accelerated two-way wet-cloth coupler.
#[derive(Debug, Clone)]
pub struct WetClothCoupler {
    config: WetClothConfig,
    grid: SpatialHashGrid,
}

/// Borrowed particle state slice passed to [`WetClothCoupler::couple_step`].
#[derive(Debug)]
pub struct WetClothParticles<'a> {
    /// World-space particle positions.
    pub positions: &'a [[f32; 3]],
    /// Mutable world-space particle velocities updated by two-way momentum feedback.
    pub velocities: &'a mut [[f32; 3]],
    /// Particle masses in kilograms.
    pub masses: &'a [f32],
    /// Whether the particle batch represents snow/granular material (`true`) or liquid (`false`).
    pub is_snow: bool,
}

impl WetClothCoupler {
    /// Builds a new coupler with validated parameters and a reusable spatial hash grid.
    pub fn new(config: WetClothConfig, table_size: usize) -> Result<Self, FluidSimError> {
        config.validate()?;
        let grid = SpatialHashGrid::new(SpatialHashConfig {
            cell_size: config.interaction_radius,
            table_size,
            max_neighbors: 64,
        })?;
        Ok(Self { config, grid })
    }

    /// Returns the active configuration.
    #[must_use]
    pub const fn config(&self) -> &WetClothConfig {
        &self.config
    }

    /// Couples cloth vertices against a particle set (fluid or snow), applying two-way
    /// velocity feedback directly into `particle_velocities` and returning a GPU-ready
    /// [`ClothWetnessBuffer`].
    ///
    /// Returns an error if buffer lengths are inconsistent or edge indices are out of range.
    pub fn couple_step(
        &mut self,
        dt: f32,
        gravity: [f32; 3],
        particles: WetClothParticles<'_>,
        vertices: &[ClothVertexProxy],
        edges: &[WetClothEdge],
        state: &mut WetClothState,
    ) -> Result<ClothWetnessBuffer, FluidSimError> {
        let particle_positions = particles.positions;
        let particle_velocities = particles.velocities;
        let particle_masses = particles.masses;
        let is_snow = particles.is_snow;
        check_positive_finite("dt", dt)?;
        if particle_positions.len() != particle_velocities.len() {
            return Err(FluidSimError::LengthMismatch {
                context: "particle_velocities",
                expected: particle_positions.len(),
                actual: particle_velocities.len(),
            });
        }
        if particle_positions.len() != particle_masses.len() {
            return Err(FluidSimError::LengthMismatch {
                context: "particle_masses",
                expected: particle_positions.len(),
                actual: particle_masses.len(),
            });
        }
        for edge in edges {
            if edge.a >= vertices.len() {
                return Err(FluidSimError::InvalidEdgeIndex {
                    index: edge.a,
                    vertex_count: vertices.len(),
                });
            }
            if edge.b >= vertices.len() {
                return Err(FluidSimError::InvalidEdgeIndex {
                    index: edge.b,
                    vertex_count: vertices.len(),
                });
            }
        }

        state.sync_vertex_count(vertices);
        state.last_contact_count = 0;

        let radius = self.config.interaction_radius;
        let inv_radius = 1.0 / radius;
        let absorb_rate = if is_snow {
            self.config.snow_melt_rate
        } else {
            self.config.absorption_rate
        };

        let gravity_mag = vec3_len(gravity).max(1e-5);
        let gravity_dir = vec3_scale(gravity, 1.0 / gravity_mag);

        self.grid.rebuild(particle_positions);

        // Pass 1: sample nearby fluid/snow particles, accumulate wetness & two-way impulses.
        for (vi, vertex) in vertices.iter().enumerate() {
            let mut exposure = 0.0_f32;
            let mut rel_vel_accum = [0.0_f32; 3];
            let mut contact_weight = 0.0_f32;
            let mut local_contacts = 0usize;

            let mut feedback_entries: [Option<(usize, f32)>; 32] = [None; 32];
            let mut feedback_len = 0usize;

            self.grid
                .for_each_neighbor_bounded(vertex.position, radius, 32, |pi, _pos, d_sq| {
                    let dist = d_sq.sqrt();
                    let w = (1.0 - dist * inv_radius).max(0.0);
                    if w <= 0.0 {
                        return;
                    }
                    let pv = particle_velocities[pi];
                    let rel = vec3_sub(pv, vertex.velocity);
                    exposure += w;
                    contact_weight += w;
                    rel_vel_accum[0] += rel[0] * w;
                    rel_vel_accum[1] += rel[1] * w;
                    rel_vel_accum[2] += rel[2] * w;
                    local_contacts += 1;
                    if feedback_len < feedback_entries.len() {
                        feedback_entries[feedback_len] = Some((pi, w));
                        feedback_len += 1;
                    }
                });

            state.last_contact_count += local_contacts;

            let current_w = state.wetness[vi].clamp(0.0, 1.0);
            let absorbed = absorb_rate * exposure * (1.0 - current_w) * dt;

            // Gravity-weighted drainage: surfaces facing down/vertical shed water slightly faster.
            let down_alignment =
                (1.0 - vec3_dot(vertex.normal, gravity_dir).abs()).clamp(0.25, 1.0);
            let drained = (self.config.drainage_rate * down_alignment
                + self.config.evaporation_rate)
                * current_w
                * dt;

            let next_w = (current_w + absorbed - drained).clamp(0.0, 1.0);
            state.wetness[vi] = next_w;

            // Hydrodynamic + capillary drag on cloth vertex.
            let mut drag = [0.0_f32; 3];
            if contact_weight > 0.0 {
                let avg_rel = vec3_scale(rel_vel_accum, 1.0 / contact_weight);
                let gain = self.config.drag_coefficient * (0.25 + 0.75 * next_w);
                drag = vec3_scale(avg_rel, gain);

                // Two-way momentum exchange back onto nearby particles.
                let push_scale = self.config.fluid_push_gain * (0.2 + 0.8 * next_w) * dt;
                for entry in feedback_entries.iter().take(feedback_len).flatten() {
                    let (pi, w) = *entry;
                    let mass = particle_masses[pi].max(1e-5);
                    let rel = vec3_sub(vertex.velocity, particle_velocities[pi]);
                    let raw_impulse = vec3_scale(rel, w * push_scale);
                    let clamped_impulse =
                        vec3_clamp_len(raw_impulse, self.config.max_fluid_impulse);
                    let dv = vec3_scale(clamped_impulse, 1.0 / mass);
                    particle_velocities[pi][0] += dv[0];
                    particle_velocities[pi][1] += dv[1];
                    particle_velocities[pi][2] += dv[2];
                }
            } else if next_w > 0.0 {
                // Wet fabric experiences heavier aerodynamic drag even outside liquid.
                let air_drag = -self.config.drag_coefficient * 0.1 * next_w;
                drag = vec3_scale(vertex.velocity, air_drag);
            }
            state.drag_forces[vi] = drag;
        }

        // Pass 2: conservative capillary wicking across connected cloth edges.
        if !edges.is_empty() && self.config.capillary_diffusion_rate > 0.0 {
            state.diffusion_delta.fill(0.0);
            let alpha = (self.config.capillary_diffusion_rate * dt).clamp(0.0, 0.25);
            for edge in edges {
                if edge.a >= state.wetness.len()
                    || edge.b >= state.wetness.len()
                    || edge.a == edge.b
                {
                    continue;
                }
                let diff = state.wetness[edge.b] - state.wetness[edge.a];
                let transfer = alpha * diff;
                state.diffusion_delta[edge.a] += transfer;
                state.diffusion_delta[edge.b] -= transfer;
            }
            for (w, d) in state.wetness.iter_mut().zip(state.diffusion_delta.iter()) {
                *w = (*w + *d).clamp(0.0, 1.0);
            }
        }

        // Pass 3: update added water mass and effective vertex mass.
        for (vi, vertex) in vertices.iter().enumerate() {
            let w = state.wetness[vi].clamp(0.0, 1.0);
            let water_mass = w * self.config.max_water_mass_per_vertex;
            state.added_water_mass[vi] = water_mass;
            state.effective_mass[vi] = vertex.dry_mass.max(0.0) + water_mass;
        }

        Ok(self.export_buffer(state))
    }

    /// Exports a snapshot [`ClothWetnessBuffer`] ready for `@if(WET_CLOTH)` shader upload.
    #[must_use]
    pub fn export_buffer(&self, state: &WetClothState) -> ClothWetnessBuffer {
        let clamped: Vec<f32> = state
            .wetness
            .iter()
            .map(|&w| {
                if w.is_finite() {
                    w.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            })
            .collect();
        let vertex_count = u32::try_from(clamped.len()).unwrap_or(u32::MAX);
        ClothWetnessBuffer {
            wetness: clamped,
            darkening_strength: self.config.darkening_strength.clamp(0.0, 1.0),
            roughness_drop: self.config.roughness_drop.clamp(0.0, 1.0),
            total_water_mass: state.total_water_mass(),
            mean_wetness: state.mean_wetness(),
            max_wetness: state.max_wetness(),
            vertex_count,
        }
    }
}
