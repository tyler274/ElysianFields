//! Bevy `0.20.1` + `avian3d 0.8.0` ECS integration plugin for DFSPH fluids,
//! Mixed-MPM snow/elastoplastic/granular/fluid volumes, and two-way wet-cloth coupling.

use std::collections::BTreeMap;

use avian3d::parry::shape::TypedShape;
use avian3d::prelude::{
    AngularVelocity, Collider, ComputedMass, Forces, LinearVelocity, Position, RigidBody, Rotation,
    WriteRigidBodyForces,
};
use bevy::app::{App, FixedUpdate, Plugin};
use bevy::ecs::component::Component;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::time::{Fixed, Time};
use serde::{Deserialize, Serialize};

use crate::dfsph::{
    DfsphMetrics, DfsphSolver, FluidBoundaryShape, RigidBodyImpulse, RigidBodyProxy,
};
use crate::mixed_mpm::{MixedMpmMaterialMode, MixedMpmMetrics, MixedMpmSolver};
use crate::wet_cloth::{
    ClothVertexProxy, ClothWetnessBuffer, WetClothCoupler, WetClothEdge, WetClothParticles,
    WetClothState,
};

/// Ordered system sets scheduled inside [`FixedUpdate`] by [`AvianFluidSimPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvianFluidSimSet {
    /// Collects `avian3d` rigid-body transforms, velocities, and shapes into [`ActiveBoundaryProxies`].
    CollectBoundaries,
    /// Steps [`DfsphFluidVolume`] solvers.
    StepDfsph,
    /// Steps [`MixedMpmVolume`] solvers.
    StepMixedMpm,
    /// Couples [`WetClothCouplingTarget`] entities two-way with active fluid/snow volumes.
    CoupleWetCloth,
    /// Applies accumulated buoyancy and drag impulses to dynamic `avian3d` bodies.
    ApplyImpulses,
    /// Rebuilds the deterministic [`FluidGpuDispatchPlan`] descriptor for `RenderApp`.
    BuildDispatchPlan,
}

/// Global configuration resource for [`AvianFluidSimPlugin`].
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AvianFluidSimConfig {
    /// Fixed update frequency in Hertz (defaults to `120.0`).
    pub fixed_hz: f64,
    /// Master enable toggle for fluid/MPM/wet-cloth simulation.
    pub enabled: bool,
    /// Override gravity vector exported to wet-cloth drainage.
    pub gravity: [f32; 3],
}

impl Default for AvianFluidSimConfig {
    fn default() -> Self {
        Self {
            fixed_hz: 120.0,
            enabled: true,
            gravity: [0.0, -9.81, 0.0],
        }
    }
}

/// Kind of simulated volume associated with a [`FluidTelemetry`] component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FluidVolumeKind {
    /// Divergence-Free SPH incompressible liquid volume.
    Dfsph,
    /// Mixed-MPM / MLS-MPM continuum volume.
    MixedMpm,
}

/// ECS component wrapping a [`DfsphSolver`] volume.
#[derive(Component, Debug, Clone)]
pub struct DfsphFluidVolume {
    /// Human-readable volume label (clean-room generic label).
    pub label: String,
    /// Active DFSPH solver state.
    pub solver: DfsphSolver,
    /// Enable/pause flag for this volume.
    pub enabled: bool,
}

impl DfsphFluidVolume {
    /// Wraps a [`DfsphSolver`] as an enabled ECS volume component.
    #[must_use]
    pub fn new(label: impl Into<String>, solver: DfsphSolver) -> Self {
        Self {
            label: label.into(),
            solver,
            enabled: true,
        }
    }
}

/// ECS component wrapping a [`MixedMpmSolver`] volume.
#[derive(Component, Debug, Clone)]
pub struct MixedMpmVolume {
    /// Human-readable volume label.
    pub label: String,
    /// Active Mixed-MPM solver state.
    pub solver: MixedMpmSolver,
    /// Enable/pause flag for this volume.
    pub enabled: bool,
}

impl MixedMpmVolume {
    /// Wraps a [`MixedMpmSolver`] as an enabled ECS volume component.
    #[must_use]
    pub fn new(label: impl Into<String>, solver: MixedMpmSolver) -> Self {
        Self {
            label: label.into(),
            solver,
            enabled: true,
        }
    }
}

/// ECS component marking an `avian3d` rigid-body collider as coupled with fluid/MPM volumes.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FluidBoundaryCollider {
    /// Stable identifier used to route two-way impulses back to this entity.
    pub body_id: u64,
    /// Optional explicit analytic shape (falls back to `avian3d::Collider` when `None`).
    pub shape_override: Option<FluidBoundaryShape>,
    /// Surface friction multiplier.
    pub friction: f32,
    /// Surface restitution multiplier.
    pub restitution: f32,
}

impl FluidBoundaryCollider {
    /// Creates a coupling marker with an explicit shape override.
    #[must_use]
    pub const fn with_shape(body_id: u64, shape: FluidBoundaryShape) -> Self {
        Self {
            body_id,
            shape_override: Some(shape),
            friction: 0.1,
            restitution: 0.1,
        }
    }

    /// Creates a coupling marker that derives geometry from an entity's `avian3d::Collider`.
    #[must_use]
    pub const fn from_collider(body_id: u64) -> Self {
        Self {
            body_id,
            shape_override: None,
            friction: 0.1,
            restitution: 0.1,
        }
    }
}

/// Converts supported `avian3d::Collider` primitive shapes into [`FluidBoundaryShape`].
#[must_use]
pub fn boundary_shape_from_collider(collider: &Collider) -> Option<FluidBoundaryShape> {
    match collider.shape_scaled().as_typed_shape() {
        TypedShape::Ball(ball) => Some(FluidBoundaryShape::Sphere {
            radius: ball.radius,
        }),
        TypedShape::Cuboid(cuboid) => Some(FluidBoundaryShape::Box {
            half_extents: [
                cuboid.half_extents.x,
                cuboid.half_extents.y,
                cuboid.half_extents.z,
            ],
        }),
        TypedShape::Capsule(capsule) => Some(FluidBoundaryShape::Capsule {
            half_height: capsule.half_height(),
            radius: capsule.radius,
        }),
        TypedShape::HalfSpace(hs) => Some(FluidBoundaryShape::Plane {
            normal: [hs.normal.x, hs.normal.y, hs.normal.z],
        }),
        _ => None,
    }
}

/// ECS component coupling a cloth vertex proxy set two-way with active fluid/snow volumes.
#[derive(Component, Debug, Clone)]
pub struct WetClothCouplingTarget {
    /// Logical cloth identifier.
    pub cloth_id: String,
    /// Two-way spatial-hash wet-cloth coupler.
    pub coupler: WetClothCoupler,
    /// Current cloth vertex proxies synchronized by the host cloth solver.
    pub vertices: Vec<ClothVertexProxy>,
    /// Cloth edge connectivity for conservative capillary wicking.
    pub edges: Vec<WetClothEdge>,
    /// Persistent per-vertex wetness, mass, and drag state.
    pub state: WetClothState,
    /// Most recently exported GPU-ready `@if(WET_CLOTH)` buffer.
    pub export_buffer: ClothWetnessBuffer,
    /// Enable/pause toggle for this target.
    pub enabled: bool,
}

impl WetClothCouplingTarget {
    /// Creates a new wet-cloth coupling target sized to `vertices`.
    #[must_use]
    pub fn new(
        cloth_id: impl Into<String>,
        coupler: WetClothCoupler,
        vertices: Vec<ClothVertexProxy>,
        edges: Vec<WetClothEdge>,
    ) -> Self {
        let state = WetClothState::with_vertex_count(vertices.len());
        let export_buffer = coupler.export_buffer(&state);
        Self {
            cloth_id: cloth_id.into(),
            coupler,
            vertices,
            edges,
            state,
            export_buffer,
            enabled: true,
        }
    }
}

/// Per-volume telemetry ECS component updated every `FixedUpdate` step.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct FluidTelemetry {
    /// Active volume solver kind.
    pub kind: Option<FluidVolumeKind>,
    /// Number of simulated particles in the volume.
    pub particle_count: usize,
    /// Cumulative `FixedUpdate` ticks executed.
    pub ticks: u64,
    /// Latest DFSPH metrics (populated when `kind == Some(FluidVolumeKind::Dfsph)`).
    pub dfsph: Option<DfsphMetrics>,
    /// Latest Mixed-MPM metrics (populated when `kind == Some(FluidVolumeKind::MixedMpm)`).
    pub mixed_mpm: Option<MixedMpmMetrics>,
    /// Total rigid-body impulses emitted in the most recent tick.
    pub rigid_impulses_emitted: usize,
}

/// Transient resource holding `avian3d` boundary snapshots for the current tick.
#[derive(Resource, Debug, Clone, Default)]
pub struct ActiveBoundaryProxies {
    /// Ordered list of active rigid-body proxies.
    pub proxies: Vec<RigidBodyProxy>,
}

/// Transient resource accumulating fluid/MPM impulses to apply to dynamic `avian3d` bodies.
#[derive(Resource, Debug, Clone, Default)]
pub struct PendingRigidImpulses {
    /// Summed impulses indexed by `body_id`.
    pub by_body_id: BTreeMap<u64, RigidBodyImpulse>,
    /// Total impulses applied during the most recent tick.
    pub last_applied_count: usize,
}

/// Ordered GPU compute pass identifiers for `RenderApp` execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuPassKind {
    /// Count particles per spatial-hash bucket.
    SpatialHashCount,
    /// Exclusive prefix sum over spatial-hash bucket counts.
    SpatialHashPrefixSum,
    /// Scatter particle indices into sorted bucket order.
    SpatialHashScatter,
    /// DFSPH density and stiffness factor `alpha_i` pass.
    DfsphDensityAlpha,
    /// DFSPH divergence-free velocity projection pass.
    DfsphDivergenceSolve,
    /// DFSPH non-pressure forces and tentative velocity advection pass.
    DfsphForceAdvect,
    /// DFSPH constant-density velocity projection pass.
    DfsphDensitySolve,
    /// Mixed-MPM particle-to-grid scatter pass.
    MixedMpmP2G,
    /// Mixed-MPM grid velocity update, compatibility solve, and boundary projection.
    MixedMpmGridSolve,
    /// Mixed-MPM grid-to-particle transfer and constitutive yield projection.
    MixedMpmG2P,
    /// Wet-cloth fluid/snow particle sampling pass.
    WetClothSample,
    /// Wet-cloth capillary diffusion, drainage, and `@if(WET_CLOTH)` buffer update.
    WetClothDrainage,
}

/// Single deterministic GPU compute dispatch descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuDispatchPass {
    /// Logical compute pass kind.
    pub kind: GpuPassKind,
    /// Volume or target ordinal within its category.
    pub target_index: u32,
    /// Compute workgroup dispatch dimensions `[x, y, z]`.
    pub workgroups: [u32; 3],
    /// Declared workgroup local size `[x, y, z]`.
    pub workgroup_size: [u32; 3],
    /// Estimated storage-buffer footprint in bytes touched by this pass.
    pub buffer_bytes: u64,
}

/// Deterministic GPU compute dispatch plan resource prepared for `RenderApp`.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FluidGpuDispatchPlan {
    /// Simulation tick index this plan corresponds to.
    pub frame_tick: u64,
    /// Ordered sequence of compute dispatches for the frame.
    pub passes: Vec<GpuDispatchPass>,
    /// Total estimated GPU storage buffer bytes across all planned passes.
    pub total_buffer_bytes: u64,
}

impl FluidGpuDispatchPlan {
    /// Returns the number of scheduled compute passes.
    #[must_use]
    pub fn pass_count(&self) -> usize {
        self.passes.len()
    }
}

/// Bevy `0.20.1` + `avian3d 0.8.0` plugin registering DFSPH fluid, Mixed-MPM, and
/// two-way wet-cloth coupling inside [`FixedUpdate`].
#[derive(Debug, Default, Clone, Copy)]
pub struct AvianFluidSimPlugin;

impl Plugin for AvianFluidSimPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<AvianFluidSimConfig>() {
            app.init_resource::<AvianFluidSimConfig>();
        }
        let hz = app
            .world()
            .resource::<AvianFluidSimConfig>()
            .fixed_hz
            .max(1.0);

        app.init_resource::<ActiveBoundaryProxies>()
            .init_resource::<PendingRigidImpulses>()
            .init_resource::<FluidGpuDispatchPlan>()
            .insert_resource(Time::<Fixed>::from_seconds(1.0 / hz))
            .configure_sets(
                FixedUpdate,
                (
                    AvianFluidSimSet::CollectBoundaries,
                    AvianFluidSimSet::StepDfsph,
                    AvianFluidSimSet::StepMixedMpm,
                    AvianFluidSimSet::CoupleWetCloth,
                    AvianFluidSimSet::ApplyImpulses,
                    AvianFluidSimSet::BuildDispatchPlan,
                )
                    .chain(),
            )
            .add_systems(
                FixedUpdate,
                collect_boundary_proxies.in_set(AvianFluidSimSet::CollectBoundaries),
            )
            .add_systems(
                FixedUpdate,
                step_dfsph_volumes.in_set(AvianFluidSimSet::StepDfsph),
            )
            .add_systems(
                FixedUpdate,
                step_mixed_mpm_volumes.in_set(AvianFluidSimSet::StepMixedMpm),
            )
            .add_systems(
                FixedUpdate,
                step_wet_cloth_targets.in_set(AvianFluidSimSet::CoupleWetCloth),
            )
            .add_systems(
                FixedUpdate,
                apply_rigid_body_impulses.in_set(AvianFluidSimSet::ApplyImpulses),
            )
            .add_systems(
                FixedUpdate,
                update_gpu_dispatch_plan.in_set(AvianFluidSimSet::BuildDispatchPlan),
            );
    }
}

type BoundaryColliderQueryItem<'a> = (
    &'a FluidBoundaryCollider,
    &'a Position,
    &'a Rotation,
    Option<&'a LinearVelocity>,
    Option<&'a AngularVelocity>,
    Option<&'a ComputedMass>,
    Option<&'a RigidBody>,
    Option<&'a Collider>,
);

fn collect_boundary_proxies(
    config: Res<AvianFluidSimConfig>,
    mut out: ResMut<ActiveBoundaryProxies>,
    mut pending: ResMut<PendingRigidImpulses>,
    query: Query<BoundaryColliderQueryItem<'_>>,
) {
    out.proxies.clear();
    pending.by_body_id.clear();
    pending.last_applied_count = 0;

    if !config.enabled {
        return;
    }

    for (marker, pos, rot, lin_vel, ang_vel, mass, rb, collider) in &query {
        let shape = marker
            .shape_override
            .or_else(|| collider.and_then(boundary_shape_from_collider));
        let Some(shape) = shape else {
            continue;
        };
        let is_dynamic = matches!(rb, Some(RigidBody::Dynamic));
        out.proxies.push(RigidBodyProxy {
            id: marker.body_id,
            position: [pos.0.x, pos.0.y, pos.0.z],
            rotation: [rot.0.x, rot.0.y, rot.0.z, rot.0.w],
            linear_velocity: lin_vel.map_or([0.0; 3], |v| [v.0.x, v.0.y, v.0.z]),
            angular_velocity: ang_vel.map_or([0.0; 3], |w| [w.0.x, w.0.y, w.0.z]),
            mass: mass.map_or(0.0, |m| m.value()),
            shape,
            is_dynamic,
        });
    }
    // Keep deterministic ordering across archetypes/entity generation order.
    out.proxies.sort_by_key(|p| p.id);
}

fn step_dfsph_volumes(
    config: Res<AvianFluidSimConfig>,
    time: Res<Time<Fixed>>,
    boundaries: Res<ActiveBoundaryProxies>,
    mut pending: ResMut<PendingRigidImpulses>,
    mut query: Query<(&mut DfsphFluidVolume, Option<&mut FluidTelemetry>)>,
) {
    if !config.enabled {
        return;
    }
    let dt = time.delta_secs();
    for (mut vol, telemetry) in &mut query {
        if !vol.enabled {
            continue;
        }
        let impulses = vol.solver.step(dt, &boundaries.proxies);
        let impulse_count = impulses.len();
        for imp in impulses {
            let entry = pending
                .by_body_id
                .entry(imp.body_id)
                .or_insert_with(|| RigidBodyImpulse {
                    body_id: imp.body_id,
                    ..RigidBodyImpulse::default()
                });
            for axis in 0..3 {
                entry.linear_impulse[axis] += imp.linear_impulse[axis];
                entry.angular_impulse[axis] += imp.angular_impulse[axis];
            }
            entry.submerged_particles += imp.submerged_particles;
        }
        if let Some(mut tel) = telemetry {
            tel.kind = Some(FluidVolumeKind::Dfsph);
            tel.particle_count = vol.solver.particle_count();
            tel.ticks += 1;
            tel.dfsph = Some(*vol.solver.last_metrics());
            tel.mixed_mpm = None;
            tel.rigid_impulses_emitted = impulse_count;
        }
    }
}

fn step_mixed_mpm_volumes(
    config: Res<AvianFluidSimConfig>,
    time: Res<Time<Fixed>>,
    boundaries: Res<ActiveBoundaryProxies>,
    mut pending: ResMut<PendingRigidImpulses>,
    mut query: Query<(&mut MixedMpmVolume, Option<&mut FluidTelemetry>)>,
) {
    if !config.enabled {
        return;
    }
    let dt = time.delta_secs();
    for (mut vol, telemetry) in &mut query {
        if !vol.enabled {
            continue;
        }
        let impulses = vol.solver.step(dt, &boundaries.proxies);
        let impulse_count = impulses.len();
        for imp in impulses {
            let entry = pending
                .by_body_id
                .entry(imp.body_id)
                .or_insert_with(|| RigidBodyImpulse {
                    body_id: imp.body_id,
                    ..RigidBodyImpulse::default()
                });
            for axis in 0..3 {
                entry.linear_impulse[axis] += imp.linear_impulse[axis];
                entry.angular_impulse[axis] += imp.angular_impulse[axis];
            }
            entry.submerged_particles += imp.submerged_particles;
        }
        if let Some(mut tel) = telemetry {
            tel.kind = Some(FluidVolumeKind::MixedMpm);
            tel.particle_count = vol.solver.particle_count();
            tel.ticks += 1;
            tel.dfsph = None;
            tel.mixed_mpm = Some(*vol.solver.last_metrics());
            tel.rigid_impulses_emitted = impulse_count;
        }
    }
}

fn step_wet_cloth_targets(
    config: Res<AvianFluidSimConfig>,
    time: Res<Time<Fixed>>,
    mut cloth_query: Query<&mut WetClothCouplingTarget>,
    mut dfsph_query: Query<&mut DfsphFluidVolume>,
    mut mpm_query: Query<&mut MixedMpmVolume>,
) {
    if !config.enabled {
        return;
    }
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    // Gather particle buffers once per tick for clean two-way feedback.
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut velocities: Vec<[f32; 3]> = Vec::new();
    let mut masses: Vec<f32> = Vec::new();
    let mut is_snow_any = false;

    for vol in &dfsph_query {
        if !vol.enabled || vol.solver.particle_count() == 0 {
            continue;
        }
        positions.extend_from_slice(vol.solver.positions());
        velocities.extend_from_slice(vol.solver.velocities());
        masses.extend_from_slice(vol.solver.masses());
    }
    let dfsph_total = positions.len();

    for vol in &mpm_query {
        if !vol.enabled || vol.solver.particle_count() == 0 {
            continue;
        }
        if matches!(
            vol.solver.config().mode,
            MixedMpmMaterialMode::Snow | MixedMpmMaterialMode::Granular
        ) {
            is_snow_any = true;
        }
        for p in vol.solver.particles() {
            positions.push(p.position);
            velocities.push(p.velocity);
            masses.push(p.mass);
        }
    }

    for mut target in &mut cloth_query {
        if !target.enabled {
            continue;
        }
        let target_ref = &mut *target;
        let is_snow = is_snow_any && dfsph_total == 0;
        if let Ok(buffer) = target_ref.coupler.couple_step(
            dt,
            config.gravity,
            WetClothParticles {
                positions: &positions,
                velocities: &mut velocities,
                masses: &masses,
                is_snow,
            },
            &target_ref.vertices,
            &target_ref.edges,
            &mut target_ref.state,
        ) {
            target_ref.export_buffer = buffer;
        }
    }

    // Write back updated velocities to source DFSPH and Mixed-MPM volumes.
    let mut cursor = 0usize;
    for mut vol in &mut dfsph_query {
        if !vol.enabled || vol.solver.particle_count() == 0 {
            continue;
        }
        let len = vol.solver.particle_count();
        vol.solver
            .velocities_mut()
            .copy_from_slice(&velocities[cursor..cursor + len]);
        cursor += len;
    }
    for mut vol in &mut mpm_query {
        if !vol.enabled || vol.solver.particle_count() == 0 {
            continue;
        }
        for p in vol.solver.particles_mut() {
            p.velocity = velocities[cursor];
            cursor += 1;
        }
    }
}

fn apply_rigid_body_impulses(
    config: Res<AvianFluidSimConfig>,
    mut pending: ResMut<PendingRigidImpulses>,
    mut bodies: Query<(&FluidBoundaryCollider, Forces)>,
) {
    if !config.enabled || pending.by_body_id.is_empty() {
        return;
    }
    let mut applied = 0usize;
    for (marker, mut forces) in &mut bodies {
        if let Some(imp) = pending.by_body_id.get(&marker.body_id) {
            forces.apply_linear_impulse(bevy::math::Vec3::from_array(imp.linear_impulse));
            forces.apply_angular_impulse(bevy::math::Vec3::from_array(imp.angular_impulse));
            applied += 1;
        }
    }
    pending.last_applied_count = applied;
}

fn update_gpu_dispatch_plan(
    config: Res<AvianFluidSimConfig>,
    mut plan: ResMut<FluidGpuDispatchPlan>,
    dfsph_query: Query<&DfsphFluidVolume>,
    mpm_query: Query<&MixedMpmVolume>,
    cloth_query: Query<&WetClothCouplingTarget>,
) {
    plan.passes.clear();
    plan.total_buffer_bytes = 0;
    if !config.enabled {
        return;
    }
    plan.frame_tick = plan.frame_tick.saturating_add(1);

    let wg = 256u32;
    let mut push_pass = |kind: GpuPassKind, target_index: u32, items: usize, buffer_bytes: u64| {
        let items_u32 = u32::try_from(items).unwrap_or(u32::MAX);
        let groups = (items_u32.saturating_add(wg - 1) / wg).max(1);
        plan.passes.push(GpuDispatchPass {
            kind,
            target_index,
            workgroups: [groups, 1, 1],
            workgroup_size: [wg, 1, 1],
            buffer_bytes,
        });
        plan.total_buffer_bytes = plan.total_buffer_bytes.saturating_add(buffer_bytes);
    };

    for (idx, vol) in dfsph_query.iter().enumerate() {
        if !vol.enabled {
            continue;
        }
        let n = vol.solver.particle_count();
        let layout = vol.solver.spatial_hash_layout();
        let hash_bytes = layout.total_bytes();
        let p_bytes = (n as u64).saturating_mul(64);
        let idx = u32::try_from(idx).unwrap_or(u32::MAX);
        push_pass(GpuPassKind::SpatialHashCount, idx, n, hash_bytes);
        push_pass(
            GpuPassKind::SpatialHashPrefixSum,
            idx,
            layout.table_size as usize,
            layout.counts_bytes.saturating_add(layout.offsets_bytes),
        );
        push_pass(GpuPassKind::SpatialHashScatter, idx, n, hash_bytes);
        push_pass(GpuPassKind::DfsphDensityAlpha, idx, n, p_bytes);
        push_pass(GpuPassKind::DfsphDivergenceSolve, idx, n, p_bytes);
        push_pass(GpuPassKind::DfsphForceAdvect, idx, n, p_bytes);
        push_pass(GpuPassKind::DfsphDensitySolve, idx, n, p_bytes);
    }

    for (idx, vol) in mpm_query.iter().enumerate() {
        if !vol.enabled {
            continue;
        }
        let n = vol.solver.particle_count();
        let g = vol.solver.grid_node_count();
        let p_bytes = (n as u64).saturating_mul(128);
        let g_bytes = (g as u64).saturating_mul(24);
        let idx = u32::try_from(idx).unwrap_or(u32::MAX);
        push_pass(
            GpuPassKind::MixedMpmP2G,
            idx,
            n,
            p_bytes.saturating_add(g_bytes),
        );
        push_pass(GpuPassKind::MixedMpmGridSolve, idx, g, g_bytes);
        push_pass(
            GpuPassKind::MixedMpmG2P,
            idx,
            n,
            p_bytes.saturating_add(g_bytes),
        );
    }

    for (idx, target) in cloth_query.iter().enumerate() {
        if !target.enabled {
            continue;
        }
        let v = target.vertices.len();
        let bytes = (v as u64).saturating_mul(32);
        let idx = u32::try_from(idx).unwrap_or(u32::MAX);
        push_pass(GpuPassKind::WetClothSample, idx, v, bytes);
        push_pass(GpuPassKind::WetClothDrainage, idx, v, bytes);
    }
}
