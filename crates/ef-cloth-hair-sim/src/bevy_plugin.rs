//! Opt-in Bevy `0.20.1` plugin running deterministic 120 Hz XPBD Cosserat hair and
//! garment cloth simulations inside [`FixedUpdate`].

use bevy::app::{App, FixedUpdate, Plugin, Update};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::ResMut;
use bevy::time::{Fixed, Time};

use crate::cloth::ClothSolver;
use crate::hair::{BodyCapsule, FIXED_DT, HairSolver, MAX_SUBSTEPS};
use crate::memory::SimulationArenaBudget;

/// ECS message updating the external wind acceleration applied to hair and cloth solvers.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct ClothHairWindEvent {
    /// External wind acceleration vector `[ax, ay, az]` in `m/s^2`.
    pub acceleration: [f32; 3],
}

/// Optional anchor component marking a character rig whose secondary motion is simulated.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ClothHairAnchorEntity {
    /// Logical character rig identifier.
    pub rig_id: String,
}

/// Aggregate telemetry updated every `FixedUpdate` tick by [`ClothHairSimPlugin`].
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct ClothHairTickStats {
    /// Number of `FixedUpdate` ticks executed.
    pub fixed_ticks: u64,
    /// Cumulative simulated time in seconds (`fixed_ticks * FIXED_DT`).
    pub total_sim_secs: f64,
    /// Total active Cosserat hair nodes across all strands.
    pub hair_node_count: usize,
    /// Total active garment cloth vertices across all panels.
    pub cloth_vertex_count: usize,
    /// Most recent solver error string, if any step failed validation.
    pub last_error: Option<String>,
}

/// Bevy ECS resource wrapping deterministic [`HairSolver`] and [`ClothSolver`] state.
#[derive(Resource, Debug, Clone)]
pub struct ClothHairSimResource {
    /// Active 120 Hz XPBD Cosserat hair solver.
    pub hair: HairSolver,
    /// Active 120 Hz XPBD garment cloth solver.
    pub cloth: ClothSolver,
    /// Base gravity acceleration `[gx, gy, gz]` in `m/s^2`.
    pub gravity: [f32; 3],
    /// External wind acceleration `[wx, wy, wz]` in `m/s^2`.
    pub wind: [f32; 3],
    /// Body collision capsules shared by hair and cloth solvers.
    pub capsules: Vec<BodyCapsule>,
    /// XPBD constraint sub-iterations per fixed tick for hair.
    pub hair_iterations: usize,
    /// Master enable toggle for simulation ticks.
    pub enabled: bool,
}

impl Default for ClothHairSimResource {
    fn default() -> Self {
        let budget = SimulationArenaBudget::default();
        Self {
            hair: HairSolver::new(budget),
            cloth: ClothSolver::new(budget),
            gravity: [0.0, -9.81, 0.0],
            wind: [0.0, 0.0, 0.0],
            capsules: Vec::new(),
            hair_iterations: 4,
            enabled: true,
        }
    }
}

impl ClothHairSimResource {
    /// Returns gravity plus external wind acceleration.
    #[must_use]
    pub fn total_acceleration(&self) -> [f32; 3] {
        [
            self.gravity[0] + self.wind[0],
            self.gravity[1] + self.wind[1],
            self.gravity[2] + self.wind[2],
        ]
    }
}

/// Bevy `0.20.1` plugin executing deterministic 120 Hz hair and cloth XPBD simulation in
/// [`FixedUpdate`] with optional `bevy_gizmos` wireframe debug rendering (`cloth-gizmos`).
#[derive(Debug, Default, Clone, Copy)]
pub struct ClothHairSimPlugin;

impl Plugin for ClothHairSimPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<ClothHairSimResource>() {
            app.init_resource::<ClothHairSimResource>();
        }
        if !app.world().contains_resource::<ClothHairTickStats>() {
            app.init_resource::<ClothHairTickStats>();
        }

        // Lock FixedUpdate timestep to exact 120 Hz FIXED_DT.
        app.insert_resource(Time::<Fixed>::from_seconds(f64::from(FIXED_DT)))
            .add_message::<ClothHairWindEvent>()
            .add_systems(Update, apply_cloth_hair_wind_events)
            .add_systems(FixedUpdate, step_cloth_hair_fixed);

        #[cfg(feature = "cloth-gizmos")]
        {
            use bevy::ecs::schedule::IntoScheduleConfigs;
            use bevy::ecs::schedule::common_conditions::resource_exists;
            use bevy::gizmos::config::GizmoConfigStore;

            app.add_systems(
                Update,
                draw_cloth_hair_gizmos.run_if(resource_exists::<GizmoConfigStore>),
            );
        }
    }
}

fn apply_cloth_hair_wind_events(
    mut events: MessageReader<ClothHairWindEvent>,
    mut sim: ResMut<ClothHairSimResource>,
) {
    for event in events.read() {
        if event.acceleration.iter().all(|c| c.is_finite()) {
            sim.wind = event.acceleration;
        }
    }
}

fn step_cloth_hair_fixed(
    mut sim: ResMut<ClothHairSimResource>,
    mut stats: ResMut<ClothHairTickStats>,
) {
    if !sim.enabled {
        return;
    }

    let accel = sim.total_acceleration();
    let capsules = sim.capsules.clone();
    let iterations = sim.hair_iterations.clamp(1, MAX_SUBSTEPS);
    let mut error = None;

    if !sim.hair.strands.is_empty()
        && let Err(err) = sim.hair.step(accel, &capsules, iterations)
    {
        error = Some(format!("hair: {err}"));
    }
    if error.is_none()
        && !sim.cloth.panels.is_empty()
        && let Err(err) = sim.cloth.step(accel, &capsules)
    {
        error = Some(format!("cloth: {err}"));
    }

    stats.fixed_ticks = stats.fixed_ticks.saturating_add(1);
    stats.total_sim_secs += f64::from(FIXED_DT);
    stats.hair_node_count = sim.hair.total_nodes();
    stats.cloth_vertex_count = sim.cloth.total_vertices();
    stats.last_error = error;
}

#[cfg(feature = "cloth-gizmos")]
fn draw_cloth_hair_gizmos(
    mut gizmos: bevy::gizmos::prelude::Gizmos,
    sim: bevy::ecs::system::Res<ClothHairSimResource>,
) {
    use bevy::color::Color;
    use bevy::math::Vec3;

    let hair_color = Color::srgb(0.95, 0.72, 0.35);
    for strand in &sim.hair.strands {
        for pair in strand.nodes.windows(2) {
            gizmos.line(
                Vec3::from_array(pair[0].pos),
                Vec3::from_array(pair[1].pos),
                hair_color,
            );
        }
    }

    let cloth_color = Color::srgb(0.45, 0.85, 0.95);
    for panel in &sim.cloth.panels {
        for edge in &panel.edges {
            if let (Some(a), Some(b)) = (panel.vertices.get(edge.a), panel.vertices.get(edge.b)) {
                gizmos.line(
                    Vec3::from_array(a.pos),
                    Vec3::from_array(b.pos),
                    cloth_color,
                );
            }
        }
    }
}
