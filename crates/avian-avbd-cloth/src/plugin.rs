//! Bevy `0.20.1` + `avian3d 0.8.0` ECS plugin integration and deterministic
//! GPU compute dispatch planning.

use avian3d::PhysicsPlugins;
use avian3d::parry::shape::TypedShape;
use avian3d::prelude::{Collider, PhysicsSystems};
use bevy::MinimalPlugins;
use bevy::app::{App, FixedPostUpdate, Plugin};
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::math::Vec3;
use bevy::time::Time;
use bevy::transform::TransformPlugin;
use bevy::transform::components::{GlobalTransform, Transform};
use serde::{Deserialize, Serialize};

use crate::avbd::{AvbdSolver, AvbdStepStats};
use crate::garter_strap::{GarterStrapRig, SkindentationContactBuffer, ThighCapsuleProxy};
use crate::jiggle::SoftTissueJiggleChain;
use crate::ogc::{OgcConfig, OgcContact, OgcObstacle, OgcProjectionStats, OgcSolver};
use crate::{DEFAULT_FIXED_DT, MAX_TIMESTAMP_GAP_SECS};

/// Maximum AVBD substeps permitted per fixed tick in [`AvianAvbdClothPlugin`].
pub const MAX_AVBD_SUBSTEPS: u32 = 32;

/// System sets executed by [`AvianAvbdClothPlugin`] inside `FixedPostUpdate`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvbdClothSystems {
    /// Syncs `avian3d` capsule/sphere/plane/triangle colliders into [`ClothContactField`].
    SyncColliders,
    /// Steps [`AvbdClothMesh`] solvers with OGC barrier forces and penetration-free projection.
    StepAvbdCloth,
    /// Evaluates [`GarterStrapRig`] centerlines against synced limb capsule proxies.
    StepGarterStraps,
    /// Advances [`SoftTissueJiggleChain`] secondary motion at 120 Hz.
    StepJiggleChains,
    /// Writes per-vertex [`SkindentationContactBuffer`] outputs and refreshes [`AvbdGpuDispatchPlan`].
    ExportSkindentation,
}

/// Global configuration resource for [`AvianAvbdClothPlugin`].
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AvbdClothConfig {
    /// Fixed simulation step size in seconds (defaults to `1/120` s).
    pub fixed_dt: f32,
    /// Maximum allowed delta before jiggle chains reset cleanly (seconds).
    pub max_timestamp_gap_secs: f32,
    /// Global gravity vector (m/s^2).
    pub gravity: Vec3,
    /// Solver substeps executed per fixed tick.
    pub substeps: u32,
    /// GPU compute workgroup size exported in [`AvbdGpuDispatchPlan`].
    pub gpu_workgroup_size: u32,
}

impl Default for AvbdClothConfig {
    fn default() -> Self {
        Self {
            fixed_dt: DEFAULT_FIXED_DT,
            max_timestamp_gap_secs: MAX_TIMESTAMP_GAP_SECS,
            gravity: Vec3::new(0.0, -9.81, 0.0),
            substeps: 1,
            gpu_workgroup_size: 64,
        }
    }
}

/// Buffer layout entry inside [`AvbdGpuDispatchPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvbdGpuBufferLayout {
    /// WGSL storage buffer binding index.
    pub binding: u32,
    /// Logical buffer identifier.
    pub name: String,
    /// Element stride in bytes.
    pub stride_bytes: usize,
    /// Total number of elements across the dispatch batch.
    pub element_count: usize,
    /// Total byte size (`stride_bytes * element_count`).
    pub total_bytes: usize,
    /// Usage tag (`"read"`, `"read_write"`).
    pub access: String,
}

/// Per-color dispatch descriptor for conflict-free GPU AVBD sweeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvbdGpuColorPass {
    /// Graph color index.
    pub color: u32,
    /// Vertex offset within the flattened color index buffer.
    pub vertex_offset: usize,
    /// Number of vertices updated in parallel by this pass.
    pub vertex_count: usize,
    /// Compute workgroup dispatch count `ceil(vertex_count / workgroup_size)`.
    pub workgroup_count: u32,
}

/// Deterministic GPU compute dispatch plan exported for `RenderApp` integration.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AvbdGpuDispatchPlan {
    /// Format version for downstream render-graph consumers.
    pub schema_version: u32,
    /// Workgroup size assumed by `color_passes`.
    pub workgroup_size: u32,
    /// Number of active [`AvbdClothMesh`] entities included in the plan.
    pub cloth_entity_count: usize,
    /// Total simulated cloth vertices.
    pub total_vertices: usize,
    /// Total distance/strap constraints.
    pub total_distance_constraints: usize,
    /// Total dihedral bend constraints.
    pub total_bend_constraints: usize,
    /// Total pin constraints.
    pub total_pin_constraints: usize,
    /// Total synced OGC obstacles.
    pub total_obstacles: usize,
    /// Total skindentation export vertices.
    pub total_skindentation_vertices: usize,
    /// Deterministic storage buffer bindings.
    pub buffers: Vec<AvbdGpuBufferLayout>,
    /// Conflict-free graph-color compute passes.
    pub color_passes: Vec<AvbdGpuColorPass>,
}

/// ECS component wrapping an [`AvbdSolver`] cloth mesh instance.
#[derive(Component, Debug, Clone)]
pub struct AvbdClothMesh {
    /// Authoritative AVBD solver state.
    pub solver: AvbdSolver,
    /// Rest-pose vertex positions used for area stretch and skindentation calculations.
    pub rest_positions: Vec<Vec3>,
    /// Surface triangle indices.
    pub triangles: Vec<[usize; 3]>,
    /// Garment stacking layer ordinal (`0` = innermost).
    pub layer_id: u32,
    /// Physical shell thickness (meters).
    pub layer_thickness: f32,
    /// Telemetry from the most recent AVBD step.
    pub last_stats: AvbdStepStats,
}

impl AvbdClothMesh {
    /// Constructs a new cloth mesh component from a configured [`AvbdSolver`].
    #[must_use]
    pub fn new(solver: AvbdSolver, triangles: Vec<[usize; 3]>) -> Self {
        let rest_positions = solver.positions.clone();
        Self {
            solver,
            rest_positions,
            triangles,
            layer_id: 0,
            layer_thickness: 0.002,
            last_stats: AvbdStepStats::default(),
        }
    }
}

/// ECS component storing synced OGC obstacles and latest projection diagnostics.
#[derive(Component, Debug, Clone, Default)]
pub struct ClothContactField {
    /// Active OGC obstacle list (including static and `avian3d`-synced volumes).
    pub obstacles: Vec<OgcObstacle>,
    /// OGC solver parameters.
    pub config: OgcConfig,
    /// Contact samples recorded during the latest projection pass.
    pub active_contacts: Vec<OgcContact>,
    /// Summary statistics from the latest projection pass.
    pub last_stats: OgcProjectionStats,
}

/// Marker/metadata component attached to an `avian3d` capsule collider entity
/// to expose soft-tissue compliance parameters to [`GarterStrapRig`] systems.
#[derive(Component, Debug, Clone, Copy)]
pub struct ThighCapsuleColliderProxy {
    /// Skin compliance (meters per unit normalized pressure).
    pub skin_compliance: f32,
    /// Volume-preserving Poisson-like lateral bulge ratio.
    pub bulge_ratio: f32,
    /// Synced world-space capsule geometry updated every fixed tick.
    pub synced: ThighCapsuleProxy,
}

impl ThighCapsuleColliderProxy {
    /// Creates a new proxy configuration with anatomical defaults.
    #[must_use]
    pub fn new(skin_compliance: f32, bulge_ratio: f32) -> Self {
        Self {
            skin_compliance,
            bulge_ratio,
            synced: ThighCapsuleProxy::new(0, Vec3::ZERO, Vec3::NEG_Y * 0.35, 0.07),
        }
    }
}

impl Default for ThighCapsuleColliderProxy {
    fn default() -> Self {
        Self::new(0.0035, 1.0)
    }
}

/// ECS component holding a mesh's exported [`SkindentationContactBuffer`].
#[derive(Component, Debug, Clone, Default)]
pub struct SkindentationSurface {
    /// Optional strap rig driving indentation on this surface.
    pub strap_entity: Option<Entity>,
    /// Optional thigh capsule collider proxy entity.
    pub capsule_entity: Option<Entity>,
    /// Latest exported GPU-ready contact buffer.
    pub buffer: SkindentationContactBuffer,
}

/// Bevy `0.20.1` + `avian3d 0.8.0` plugin wiring AVBD cloth, OGC contact,
/// garter-strap skindentation, and soft-tissue jiggle into `FixedPostUpdate`.
#[derive(Debug, Default, Clone, Copy)]
pub struct AvianAvbdClothPlugin;

impl Plugin for AvianAvbdClothPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AvbdClothConfig>()
            .init_resource::<AvbdGpuDispatchPlan>()
            .configure_sets(
                FixedPostUpdate,
                (
                    AvbdClothSystems::SyncColliders,
                    AvbdClothSystems::StepAvbdCloth,
                    AvbdClothSystems::StepGarterStraps,
                    AvbdClothSystems::StepJiggleChains,
                    AvbdClothSystems::ExportSkindentation,
                )
                    .chain()
                    .after(PhysicsSystems::Last),
            )
            .add_systems(
                FixedPostUpdate,
                sync_avian_colliders_system.in_set(AvbdClothSystems::SyncColliders),
            )
            .add_systems(
                FixedPostUpdate,
                step_avbd_cloth_system.in_set(AvbdClothSystems::StepAvbdCloth),
            )
            .add_systems(
                FixedPostUpdate,
                step_garter_straps_system.in_set(AvbdClothSystems::StepGarterStraps),
            )
            .add_systems(
                FixedPostUpdate,
                step_jiggle_chains_system.in_set(AvbdClothSystems::StepJiggleChains),
            )
            .add_systems(
                FixedPostUpdate,
                export_skindentation_and_plan_system.in_set(AvbdClothSystems::ExportSkindentation),
            );
    }
}

/// Builds a headless Bevy `0.20.1` application with `MinimalPlugins`,
/// `TransformPlugin`, `avian3d 0.8.0` `PhysicsPlugins`, and [`AvianAvbdClothPlugin`].
pub fn build_headless_avbd_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        PhysicsPlugins::default(),
        AvianAvbdClothPlugin,
    ));
    app.finish();
    app.cleanup();
    app
}

fn transform_point(
    global: Option<&GlobalTransform>,
    local: Option<&Transform>,
    point: Vec3,
) -> Vec3 {
    if let Some(gt) = global {
        gt.transform_point(point)
    } else if let Some(t) = local {
        t.transform_point(point)
    } else {
        point
    }
}

fn transform_direction(
    global: Option<&GlobalTransform>,
    local: Option<&Transform>,
    dir: Vec3,
) -> Vec3 {
    let rotated = if let Some(gt) = global {
        gt.to_scale_rotation_translation().1 * dir
    } else if let Some(t) = local {
        t.rotation * dir
    } else {
        dir
    };
    rotated.try_normalize().unwrap_or(Vec3::Y)
}

type ColliderProxyQueryItem<'a> = (
    Entity,
    &'a Collider,
    Option<&'a GlobalTransform>,
    Option<&'a Transform>,
    Option<&'a mut ThighCapsuleColliderProxy>,
);

fn sync_avian_colliders_system(
    mut proxies: Query<ColliderProxyQueryItem<'_>>,
    mut fields: Query<&mut ClothContactField>,
) {
    let mut synced_obstacles: Vec<OgcObstacle> = Vec::new();

    for (entity, collider, global_tf, local_tf, proxy_opt) in &mut proxies {
        let id = entity.to_bits();
        match collider.shape_scaled().as_typed_shape() {
            TypedShape::Capsule(cap) => {
                let a = transform_point(global_tf, local_tf, cap.segment.a);
                let b = transform_point(global_tf, local_tf, cap.segment.b);
                let radius = cap.radius;
                if let Some(mut proxy) = proxy_opt {
                    proxy.synced = ThighCapsuleProxy {
                        entity_id: id,
                        a,
                        b,
                        radius,
                        skin_compliance: proxy.skin_compliance,
                        bulge_ratio: proxy.bulge_ratio,
                    };
                }
                synced_obstacles.push(OgcObstacle::Capsule {
                    id,
                    a,
                    b,
                    radius,
                    offset: 0.0,
                    layer: 0,
                    friction: 0.35,
                });
            }
            TypedShape::Ball(ball) => {
                let center = transform_point(global_tf, local_tf, Vec3::ZERO);
                synced_obstacles.push(OgcObstacle::Sphere {
                    id,
                    center,
                    radius: ball.radius,
                    offset: 0.0,
                    layer: 0,
                    friction: 0.35,
                });
            }
            TypedShape::HalfSpace(hs) => {
                let point = transform_point(global_tf, local_tf, Vec3::ZERO);
                let normal = transform_direction(global_tf, local_tf, hs.normal);
                synced_obstacles.push(OgcObstacle::Plane {
                    id,
                    point,
                    normal,
                    offset: 0.0,
                    layer: 0,
                    friction: 0.4,
                });
            }
            TypedShape::Triangle(tri) => {
                let a = transform_point(global_tf, local_tf, tri.a);
                let b = transform_point(global_tf, local_tf, tri.b);
                let c = transform_point(global_tf, local_tf, tri.c);
                synced_obstacles.push(OgcObstacle::Triangle {
                    id,
                    a,
                    b,
                    c,
                    thickness: 0.001,
                    offset: 0.0,
                    layer: 0,
                    friction: 0.35,
                });
            }
            _ => {}
        }
    }

    synced_obstacles.sort_by_key(OgcObstacle::id);

    for mut field in &mut fields {
        if !synced_obstacles.is_empty() {
            field.obstacles.clone_from(&synced_obstacles);
        }
    }
}

fn step_avbd_cloth_system(
    config: Res<AvbdClothConfig>,
    mut query: Query<(&mut AvbdClothMesh, Option<&mut ClothContactField>)>,
) {
    let substeps = config.substeps.clamp(1, MAX_AVBD_SUBSTEPS);
    let fixed_dt = if config.fixed_dt.is_finite() {
        config.fixed_dt.max(1e-5)
    } else {
        DEFAULT_FIXED_DT
    };
    let dt = fixed_dt / substeps as f32;

    for (mut cloth, field_opt) in &mut query {
        cloth.solver.params.gravity = config.gravity;
        if let Some(mut field) = field_opt {
            let ogc = OgcSolver::new(field.config);
            let mut stats = AvbdStepStats::default();
            for _ in 0..substeps {
                stats = cloth.solver.step(dt, &field.obstacles, Some(&field.config));
                let pinned = cloth.solver.hard_pinned_mask().to_vec();
                let mut contacts = std::mem::take(&mut field.active_contacts);
                let solver = &mut cloth.solver;
                let proj_stats = ogc.project_penetration_free(
                    &mut solver.positions,
                    &solver.prev_positions,
                    &pinned,
                    &field.obstacles,
                    &mut contacts,
                );
                field.active_contacts = contacts;
                field.last_stats = proj_stats;
                solver.sync_velocities_after_projection(dt);
            }
            cloth.last_stats = stats;
        } else {
            let mut stats = AvbdStepStats::default();
            for _ in 0..substeps {
                stats = cloth.solver.step(dt, &[], None);
            }
            cloth.last_stats = stats;
        }
    }
}

fn step_garter_straps_system(
    proxies: Query<&ThighCapsuleColliderProxy>,
    mut straps: Query<&mut GarterStrapRig>,
) {
    for mut strap in &mut straps {
        let Some(capsule_entity) = strap.capsule_entity else {
            continue;
        };
        let Ok(proxy) = proxies.get(capsule_entity) else {
            continue;
        };
        if let Ok(centerline) = strap.evaluate_centerline(&proxy.synced) {
            strap.cached_centerline = centerline;
        }
    }
}

fn step_jiggle_chains_system(
    time: Res<Time>,
    config: Res<AvbdClothConfig>,
    mut chains: Query<(
        &mut SoftTissueJiggleChain,
        Option<&GlobalTransform>,
        Option<&Transform>,
    )>,
) {
    let dt = if time.delta_secs() > 0.0 {
        time.delta_secs()
    } else {
        config.fixed_dt
    };
    for (mut chain, global_tf, local_tf) in &mut chains {
        if let Some(gt) = global_tf {
            let (_, rot, pos) = gt.to_scale_rotation_translation();
            chain.root_position = pos;
            chain.root_rotation = rot;
        } else if let Some(t) = local_tf {
            chain.root_position = t.translation;
            chain.root_rotation = t.rotation;
        }
        chain.max_timestamp_gap_secs = config.max_timestamp_gap_secs;
        let _reset = chain.step(dt);
    }
}

fn export_skindentation_and_plan_system(
    config: Res<AvbdClothConfig>,
    straps: Query<&GarterStrapRig>,
    proxies: Query<&ThighCapsuleColliderProxy>,
    mut surfaces: Query<(&AvbdClothMesh, &mut SkindentationSurface)>,
    all_cloth: Query<(&AvbdClothMesh, Option<&ClothContactField>)>,
    mut plan: ResMut<AvbdGpuDispatchPlan>,
) {
    let mut total_skin_verts = 0usize;
    for (cloth, mut surface) in &mut surfaces {
        if let (Some(strap_entity), Some(capsule_entity)) =
            (surface.strap_entity, surface.capsule_entity)
            && let (Ok(strap), Ok(proxy)) = (straps.get(strap_entity), proxies.get(capsule_entity))
            && let Ok(buffer) = strap.compute_skindentation_buffer(
                cloth.solver.step_count,
                &cloth.solver.positions,
                &cloth.rest_positions,
                &cloth.triangles,
                &proxy.synced,
            )
        {
            total_skin_verts += buffer.vertices.len();
            surface.buffer = buffer;
        }
    }

    // Build deterministic GPU compute dispatch plan descriptor.
    let wg_size = config.gpu_workgroup_size.max(1);
    let mut cloth_entity_count = 0usize;
    let mut total_vertices = 0usize;
    let mut total_distance = 0usize;
    let mut total_bend = 0usize;
    let mut total_pin = 0usize;
    let mut total_obstacles = 0usize;
    let mut max_colors = 0usize;
    let mut color_counts: Vec<usize> = Vec::new();

    for (cloth, field_opt) in &all_cloth {
        cloth_entity_count += 1;
        total_vertices += cloth.solver.positions.len();
        total_distance += cloth.solver.distance_constraints.len();
        total_bend += cloth.solver.dihedral_constraints.len();
        total_pin += cloth.solver.pin_constraints.len();
        if let Some(field) = field_opt {
            total_obstacles += field.obstacles.len();
        }
        let c_len = cloth.solver.coloring.color_count();
        if c_len > max_colors {
            max_colors = c_len;
            color_counts.resize(max_colors, 0);
        }
        for (c, bucket) in cloth.solver.coloring.buckets.iter().enumerate() {
            color_counts[c] += bucket.len();
        }
    }

    let mut vertex_offset = 0usize;
    let color_passes: Vec<AvbdGpuColorPass> = color_counts
        .into_iter()
        .enumerate()
        .map(|(color, vertex_count)| {
            let workgroup_count = u32::try_from(vertex_count)
                .unwrap_or(u32::MAX)
                .div_ceil(wg_size);
            let pass = AvbdGpuColorPass {
                color: color as u32,
                vertex_offset,
                vertex_count,
                workgroup_count,
            };
            vertex_offset += vertex_count;
            pass
        })
        .collect();

    let buffers = vec![
        make_layout(0, "avbd_positions", 16, total_vertices, "read_write"),
        make_layout(1, "avbd_velocities", 16, total_vertices, "read_write"),
        make_layout(
            2,
            "avbd_distance_constraints",
            48,
            total_distance,
            "read_write",
        ),
        make_layout(3, "avbd_dihedral_constraints", 48, total_bend, "read_write"),
        make_layout(4, "avbd_pin_constraints", 48, total_pin, "read"),
        make_layout(5, "ogc_obstacles", 64, total_obstacles, "read"),
        make_layout(
            6,
            "skindentation_contacts",
            36,
            total_skin_verts,
            "read_write",
        ),
    ];

    *plan = AvbdGpuDispatchPlan {
        schema_version: 1,
        workgroup_size: wg_size,
        cloth_entity_count,
        total_vertices,
        total_distance_constraints: total_distance,
        total_bend_constraints: total_bend,
        total_pin_constraints: total_pin,
        total_obstacles,
        total_skindentation_vertices: total_skin_verts,
        buffers,
        color_passes,
    };
}

fn make_layout(
    binding: u32,
    name: &str,
    stride_bytes: usize,
    element_count: usize,
    access: &str,
) -> AvbdGpuBufferLayout {
    AvbdGpuBufferLayout {
        binding,
        name: name.to_owned(),
        stride_bytes,
        element_count,
        total_bytes: stride_bytes.saturating_mul(element_count),
        access: access.to_owned(),
    }
}
