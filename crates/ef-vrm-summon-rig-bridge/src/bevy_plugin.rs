//! Opt-in Bevy `0.20.1` plugin wiring [`VrmSummonBinding`], [`SummonMaterialTable`],
//! and [`SummonChoreographyPlan`] into `bevy_gltf` [`GltfAssetLabel`] scenes and
//! `bevy_animation` [`AnimationPlayer`] entities.

use std::collections::BTreeMap;

use bevy::animation::AnimationPlayer;
use bevy::app::{App, FixedUpdate, Plugin, Update};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::gltf::GltfAssetLabel;
use bevy::math::{Quat, Vec3};
use bevy::time::{Fixed, Time};
use bevy::transform::components::Transform;
use ef_vfx_timeline::{AnimationPaceMode, ChoreographyKind, KeyframeTrack};
use ef_vrm_stage::SpeakingState;

use crate::material::{
    SummonMaterialTable, default_summon_material_table, validate_material_table,
};
use crate::pmx_hair_contact::{
    HAIR_SOLVER_HZ, HAIR_SOLVER_STEP_MS, HairContactSolver, MAT4_IDENTITY, Mat4Cols,
};
use crate::rig::{StageSlot, VrmSummonBinding, export_binding_capsules, validate_binding};
use crate::timeline::{
    SummonBeatKind, SummonChoreographyPlan, SummonTimelineEvent, build_summon_choreography_plan,
    step_summon_choreography,
};

const DEFAULT_HEADLESS_STEP_MS: u64 = 16;

/// Ordered [`Update`] sets registered by [`VrmSummonRigBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VrmSummonRigSystemSet {
    /// Drain binding registration and choreography spawn messages.
    ApplyMessages,
    /// Advance active [`SummonChoreographyPlan`] timelines and emit beat events.
    AdvancePlans,
    /// Synchronize ECS summon entity transforms, capsule counts, and `AnimationPlayer` flags.
    SyncBindings,
}

/// Ordered [`FixedUpdate`] set running the deterministic 120 Hz shoulder-drape
/// hair-contact solver.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PmxHairContactSystemSet {
    /// Advance 120 Hz hair springs and torso contact resolution.
    StepHairContact,
}

/// Aggregate telemetry for [`PmxHairContactComponent`] entities stepped in `FixedUpdate`.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct PmxHairContactMetricsResource {
    /// Total fixed-step ticks executed across all active hair-contact components.
    pub total_fixed_steps: u64,
    /// Total timestamp-gap or rotation-jump hitch resets observed.
    pub total_hitch_resets: u64,
    /// Number of active hair-contact components seen on the latest tick.
    pub active_solver_entities: usize,
    /// Configured `FixedUpdate` step frequency in Hz (120.0).
    pub fixed_hz: f64,
}

impl Default for PmxHairContactMetricsResource {
    fn default() -> Self {
        Self {
            total_fixed_steps: 0,
            total_hitch_resets: 0,
            active_solver_entities: 0,
            fixed_hz: HAIR_SOLVER_HZ,
        }
    }
}

/// ECS component attaching a deterministic 120 Hz [`HairContactSolver`] to a
/// summoned PMX/VRM character entity.
#[derive(Component, Debug, Clone)]
pub struct PmxHairContactComponent {
    /// Stateful 120 Hz shoulder-drape hair-contact solver.
    pub solver: HairContactSolver,
    /// Current head rotation quaternion `[x, y, z, w]`.
    pub head_rotation_xyzw: [f32; 4],
    /// Joint matrix palette mutated in place on each `FixedUpdate` step.
    pub palette: Vec<Mat4Cols>,
    /// Cumulative simulation time in milliseconds.
    pub elapsed_ms: f64,
    /// Number of `FixedUpdate` steps executed on this entity.
    pub step_count: u64,
    /// True when the latest step triggered a hitch reset.
    pub last_hitch_reset: bool,
}

impl PmxHairContactComponent {
    /// Constructs a component wrapping `solver` with an identity joint palette of `palette_len`.
    #[must_use]
    pub fn from_solver(solver: HairContactSolver, palette_len: usize) -> Self {
        Self {
            solver,
            head_rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            palette: vec![MAT4_IDENTITY; palette_len],
            elapsed_ms: 0.0,
            step_count: 0,
            last_hitch_reset: false,
        }
    }
}

/// ECS resource owning the validated hosiery & card-foil [`SummonMaterialTable`].
#[derive(Resource, Debug, Clone)]
pub struct VrmSummonMaterialTableResource {
    /// Validated rendering material table for summoned VRM rigs and foil cards.
    pub table: SummonMaterialTable,
    /// Most recent material validation error string, if any.
    pub last_error: Option<String>,
}

impl Default for VrmSummonMaterialTableResource {
    fn default() -> Self {
        let table = default_summon_material_table();
        let last_error = validate_material_table(&table).err().map(|e| e.to_string());
        Self { table, last_error }
    }
}

/// Active plan playback state tracked inside [`VrmSummonRigRegistry`].
#[derive(Debug, Clone)]
struct ActiveSummonPlan {
    plan: SummonChoreographyPlan,
    events: Vec<SummonTimelineEvent>,
    elapsed_ms: u64,
    next_event_index: usize,
}

/// ECS resource managing validated [`VrmSummonBinding`] entries and active plans.
#[derive(Resource, Debug, Clone, Default)]
pub struct VrmSummonRigRegistry {
    /// Registered summon rig bindings keyed by actor ID.
    pub bindings: BTreeMap<String, VrmSummonBinding>,
    /// Total summon timeline events emitted across all plans.
    pub emitted_events: u64,
    /// Most recent validation or choreography error message, if any.
    pub last_error: Option<String>,
    /// Internal active plan queue keyed by actor ID.
    active_plans: Vec<ActiveSummonPlan>,
}

impl VrmSummonRigRegistry {
    /// Number of choreography plans currently executing.
    #[must_use]
    pub fn active_plan_count(&self) -> usize {
        self.active_plans.len()
    }
}

/// ECS message validating and registering a [`VrmSummonBinding`].
#[derive(Message, Debug, Clone, PartialEq)]
pub struct RegisterVrmSummonBindingMessage(pub VrmSummonBinding);

/// ECS message compiling and starting a [`SummonChoreographyPlan`] for a bound actor.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SpawnVrmSummonPlanMessage {
    /// Target Stage3D actor identifier.
    pub actor_id: String,
    /// Tabletop card object identifier.
    pub object_id: u64,
    /// Primary Stage3D actor slot.
    pub primary_slot: StageSlot,
    /// Underlying `ef-vfx-timeline` scenario kind.
    pub choreography_kind: ChoreographyKind,
    /// Animation pace profile applied during compilation.
    pub pace_mode: AnimationPaceMode,
}

/// ECS message emitted when a scheduled [`SummonTimelineEvent`] becomes due.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct VrmSummonTimelineEventMessage(pub SummonTimelineEvent);

/// ECS component connecting a summoned VRM character rig to Bevy `0.20.1`
/// `bevy_gltf` and `bevy_animation`.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct VrmSummonEntityComponent {
    /// Stable Stage3D actor identifier.
    pub actor_id: String,
    /// Bound tabletop card object identifier.
    pub object_id: u64,
    /// Current Stage3D slot occupied by the summon.
    pub stage_slot: StageSlot,
    /// Active vocal speaking state synced from choreography beats.
    pub speaking_state: SpeakingState,
    /// glTF primary scene label formatted from [`GltfAssetLabel::Scene`].
    pub gltf_scene_label: String,
    /// Number of secondary-motion spring-bone chains validated on the rig.
    pub spring_chain_count: usize,
    /// Number of body collider capsules exported for cloth/hair simulation.
    pub capsule_count: usize,
    /// Clamped uniform tabletop spawn scale.
    pub clamped_scale: f32,
    /// Most recent lifecycle beat active on this entity.
    pub active_beat: Option<SummonBeatKind>,
    /// Active animation clip name bound to Bevy [`AnimationPlayer`].
    pub active_clip_name: String,
    /// True when a Bevy [`AnimationPlayer`] component is attached to this entity.
    pub animation_player_attached: bool,
}

impl VrmSummonEntityComponent {
    /// Creates a new summon rig component seeded from `binding`.
    #[must_use]
    pub fn from_binding(binding: &VrmSummonBinding) -> Self {
        let capsule_count = export_binding_capsules(binding)
            .map(|c| c.len())
            .unwrap_or(0);
        Self {
            actor_id: binding.actor_id.clone(),
            object_id: binding.spawn_transform.object_id,
            stage_slot: binding.stage_slot,
            speaking_state: binding.speaking_state,
            gltf_scene_label: default_vrm_gltf_scene_label(),
            spring_chain_count: binding.spring_chains.len(),
            capsule_count,
            clamped_scale: binding.spawn_transform.clamped_scale,
            active_beat: None,
            active_clip_name: "idle".to_owned(),
            animation_player_attached: false,
        }
    }
}

/// Returns the canonical Bevy `bevy_gltf` primary scene label (`"Scene0"`).
#[must_use]
pub fn default_vrm_gltf_scene_label() -> String {
    format!("{}", GltfAssetLabel::Scene(0))
}

/// Converts a [`VrmSummonBinding`]'s clamped spawn transform into a Bevy [`Transform`].
#[must_use]
pub fn binding_to_bevy_transform(binding: &VrmSummonBinding) -> Transform {
    let sp = &binding.spawn_transform;
    Transform {
        translation: Vec3::new(
            sp.world_position[0],
            sp.world_position[1],
            sp.world_position[2],
        ),
        rotation: Quat::from_rotation_y(sp.yaw_rad),
        scale: Vec3::splat(sp.clamped_scale),
    }
}

/// Opt-in Bevy `0.20.1` plugin bridging [`VrmSummonBinding`] and
/// [`SummonChoreographyPlan`] into `bevy_gltf` and `bevy_animation`.
#[derive(Debug, Default)]
pub struct VrmSummonRigBevyPlugin;

impl Plugin for VrmSummonRigBevyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrmSummonMaterialTableResource>()
            .init_resource::<VrmSummonRigRegistry>()
            .init_resource::<PmxHairContactMetricsResource>()
            .insert_resource(Time::<Fixed>::from_hz(HAIR_SOLVER_HZ))
            .add_message::<RegisterVrmSummonBindingMessage>()
            .add_message::<SpawnVrmSummonPlanMessage>()
            .add_message::<VrmSummonTimelineEventMessage>()
            .configure_sets(
                Update,
                (
                    VrmSummonRigSystemSet::ApplyMessages,
                    VrmSummonRigSystemSet::AdvancePlans,
                    VrmSummonRigSystemSet::SyncBindings,
                )
                    .chain(),
            )
            .configure_sets(FixedUpdate, PmxHairContactSystemSet::StepHairContact)
            .add_systems(
                Update,
                (
                    apply_vrm_summon_messages.in_set(VrmSummonRigSystemSet::ApplyMessages),
                    advance_vrm_summon_plans.in_set(VrmSummonRigSystemSet::AdvancePlans),
                    sync_vrm_summon_entities.in_set(VrmSummonRigSystemSet::SyncBindings),
                ),
            )
            .add_systems(
                FixedUpdate,
                step_pmx_hair_contact_fixed.in_set(PmxHairContactSystemSet::StepHairContact),
            );
    }
}

fn step_pmx_hair_contact_fixed(
    fixed_time: Option<Res<Time<Fixed>>>,
    mut metrics: ResMut<PmxHairContactMetricsResource>,
    mut query: Query<&mut PmxHairContactComponent>,
) {
    let dt_ms = fixed_time.map_or(HAIR_SOLVER_STEP_MS, |t| {
        let secs = t.delta_secs_f64();
        if secs.is_finite() && secs > 0.0 {
            secs * 1000.0
        } else {
            HAIR_SOLVER_STEP_MS
        }
    });

    let mut active = 0usize;
    for mut comp in &mut query {
        active += 1;
        comp.elapsed_ms += dt_ms;
        let head = comp.head_rotation_xyzw;
        let now_ms = comp.elapsed_ms;
        let mut palette = std::mem::take(&mut comp.palette);
        let reset_fired = comp.solver.apply_with_head_pose(now_ms, head, &mut palette);
        comp.palette = palette;
        comp.step_count = comp.step_count.saturating_add(1);
        comp.last_hitch_reset = reset_fired;
        metrics.total_fixed_steps = metrics.total_fixed_steps.saturating_add(1);
        if reset_fired {
            metrics.total_hitch_resets = metrics.total_hitch_resets.saturating_add(1);
        }
    }
    metrics.active_solver_entities = active;
}

fn apply_vrm_summon_messages(
    mut registry: ResMut<VrmSummonRigRegistry>,
    mut binding_reader: MessageReader<RegisterVrmSummonBindingMessage>,
    mut spawn_reader: MessageReader<SpawnVrmSummonPlanMessage>,
) {
    for msg in binding_reader.read() {
        match validate_binding(&msg.0) {
            Ok(()) => {
                registry
                    .bindings
                    .insert(msg.0.actor_id.clone(), msg.0.clone());
                registry.last_error = None;
            }
            Err(err) => {
                registry.last_error = Some(err.to_string());
            }
        }
    }

    for msg in spawn_reader.read() {
        match build_summon_choreography_plan(
            msg.actor_id.clone(),
            msg.object_id,
            msg.primary_slot,
            msg.choreography_kind,
            msg.pace_mode,
        )
        .and_then(|plan| {
            let events = step_summon_choreography(&plan, DEFAULT_HEADLESS_STEP_MS)?;
            Ok((plan, events))
        }) {
            Ok((plan, events)) => {
                registry.active_plans.push(ActiveSummonPlan {
                    plan,
                    events,
                    elapsed_ms: 0,
                    next_event_index: 0,
                });
                registry.last_error = None;
            }
            Err(err) => {
                registry.last_error = Some(err.to_string());
            }
        }
    }
}

fn advance_vrm_summon_plans(
    time: Option<Res<Time>>,
    mut registry: ResMut<VrmSummonRigRegistry>,
    mut event_writer: MessageWriter<VrmSummonTimelineEventMessage>,
    mut entities: Query<&mut VrmSummonEntityComponent>,
) {
    let dt_ms = time.map_or(DEFAULT_HEADLESS_STEP_MS, |t| {
        let millis = t.delta().as_millis();
        u64::try_from(millis)
            .unwrap_or(u64::MAX)
            .max(DEFAULT_HEADLESS_STEP_MS)
    });

    let mut remaining = Vec::with_capacity(registry.active_plans.len());
    let mut emitted_batch = Vec::new();

    for mut active in registry.active_plans.drain(..) {
        active.elapsed_ms = active.elapsed_ms.saturating_add(dt_ms);
        while let Some(ev) = active.events.get(active.next_event_index) {
            if ev.keyframe.time_ms <= active.elapsed_ms {
                emitted_batch.push((active.plan.actor_id.clone(), ev.clone()));
                active.next_event_index += 1;
            } else {
                break;
            }
        }

        if active.next_event_index < active.events.len()
            || active.elapsed_ms < active.plan.blocking_duration_ms
        {
            remaining.push(active);
        }
    }

    registry.active_plans = remaining;

    for (actor_id, ev) in emitted_batch {
        for mut entity in &mut entities {
            if entity.actor_id == actor_id {
                entity.stage_slot = ev.stage_slot;
                entity.speaking_state = ev.speaking_state;
                entity.active_beat = Some(ev.beat);
                if let KeyframeTrack::RigClip { rig_clip_name, .. } = &ev.keyframe.track {
                    entity.active_clip_name = rig_clip_name.clone();
                }
            }
        }
        registry.emitted_events = registry.emitted_events.saturating_add(1);
        event_writer.write(VrmSummonTimelineEventMessage(ev));
    }
}

fn sync_vrm_summon_entities(
    registry: Res<VrmSummonRigRegistry>,
    mut entities: Query<(
        &mut VrmSummonEntityComponent,
        Option<&mut Transform>,
        Option<&AnimationPlayer>,
    )>,
) {
    for (mut comp, transform, player) in &mut entities {
        comp.animation_player_attached = player.is_some();
        if let Some(binding) = registry.bindings.get(&comp.actor_id) {
            comp.spring_chain_count = binding.spring_chains.len();
            comp.clamped_scale = binding.spawn_transform.clamped_scale;
            if let Ok(capsules) = export_binding_capsules(binding) {
                comp.capsule_count = capsules.len();
            }
            if let Some(mut tf) = transform {
                *tf = binding_to_bevy_transform(binding);
            }
        }
    }
}
