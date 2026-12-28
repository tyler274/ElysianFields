//! Unified headless Bevy 0.20.1 tabletop plugin, snapshot ingestion, and digest verification.

use std::collections::{BTreeMap, BTreeSet};

use avian3d::PhysicsPlugins;
use bevy::MinimalPlugins;
use bevy::app::{App, Plugin, Update};
use bevy::ecs::entity::Entity;
use bevy::ecs::query::Has;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::ecs::system::{Query, Res};
use bevy::ecs::world::World;
use bevy::math::Vec3;
use bevy::state::app::{AppExtStates, StatesPlugin};
use bevy::state::state::{NextState, State};
use bevy::transform::TransformPlugin;
use bevy::transform::components::Transform;
use ef_commander_live_session::{CardView, RedactedTableSnapshot, fnv1a_64};
use ef_mtg_rules::{CardKind, CommanderStatus, ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

use crate::a11y::sync_card_accessibility_nodes;
use crate::arc::{TargetingArcSamples, sync_targeting_arcs};
use crate::components::{
    CARD_WIDTH, CardEntity, CardFocusState, CardHoverState, CardZone, CommanderTag, ManaSourceTag,
    TabletopCardPhysics, TabletopCardSlot, TapState, TargetableTag, TargetingArcEntity,
    normalize_or_identity, spawn_tabletop_card,
};
use crate::events::{
    TabletopInteractionLog, bridge_pointer_click, bridge_pointer_drag_drop,
    bridge_pointer_drag_start, bridge_pointer_out, bridge_pointer_over, on_card_clicked,
    on_card_drag_started, on_card_dropped_on_target, on_card_hovered,
};
use crate::states::{TabletopScreenState, TurnStepState};
use crate::tabletop_pool_and_batch_sync_bounds::MAX_TABLETOP_ENTITY_CAP;

/// Fixed deterministic simulation timestep resource used by headless physics integration.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct TabletopTimeStep {
    /// Step size in seconds (defaults to `1/60` s).
    pub dt_secs: f32,
}

impl Default for TabletopTimeStep {
    fn default() -> Self {
        Self {
            dt_secs: 1.0 / 60.0,
        }
    }
}

/// Authoritative map from [`ObjectId`] to canonical ECS [`Entity`] to prevent duplicate IDs.
#[derive(Resource, Debug, Default, Clone)]
pub struct CardEntityIndex {
    /// Ordered index mapping each rules-engine object to its single ECS entity.
    pub by_object_id: BTreeMap<ObjectId, Entity>,
}

/// Serializable snapshot of a single ECS card entity for determinism checks and debugging.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcsCardSnapshot {
    /// Rules-engine object identifier.
    pub object_id: ObjectId,
    /// Card Oracle name.
    pub oracle_name: String,
    /// Controlling or owning player seat.
    pub seat: PlayerId,
    /// Logical card zone.
    pub zone: CardZone,
    /// Tap state.
    pub tap_state: TapState,
    /// Hover/drag state.
    pub hover_state: CardHoverState,
    /// Focus state.
    pub focus_state: CardFocusState,
    /// Whether the entity carries [`CommanderTag`].
    pub is_commander: bool,
    /// Whether the entity carries [`ManaSourceTag`].
    pub is_mana_source: bool,
    /// Whether the entity carries [`TargetableTag`].
    pub is_targetable: bool,
    /// Current vertical center height quantized to tenths of a millimeter.
    pub height_tenths_mm: i32,
    /// Optional target `ObjectId` linked by an active [`TargetingArcEntity`].
    pub arc_target_object_id: Option<ObjectId>,
}

/// Serializable deterministic snapshot of the full tabletop ECS state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcsTabletopSnapshot {
    /// Active top-level screen state.
    pub screen_state: TabletopScreenState,
    /// Active turn step state.
    pub turn_step: TurnStepState,
    /// Sorted list of all card entities in the world.
    pub cards: Vec<EcsCardSnapshot>,
}

/// Registers states, resources, observers, physics smoothing, Bezier arc sync, and a11y sync.
#[derive(Debug, Default, Clone, Copy)]
pub struct TabletopEcsPlugin;

impl Plugin for TabletopEcsPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<TabletopScreenState>()
            .init_state::<TurnStepState>()
            .init_resource::<TabletopTimeStep>()
            .init_resource::<TabletopInteractionLog>()
            .init_resource::<TargetingArcSamples>()
            .init_resource::<CardEntityIndex>()
            .add_observer(on_card_hovered)
            .add_observer(on_card_clicked)
            .add_observer(on_card_drag_started)
            .add_observer(on_card_dropped_on_target)
            .add_observer(bridge_pointer_over)
            .add_observer(bridge_pointer_out)
            .add_observer(bridge_pointer_click)
            .add_observer(bridge_pointer_drag_start)
            .add_observer(bridge_pointer_drag_drop)
            .add_systems(
                Update,
                (
                    step_card_physics_and_transforms,
                    sync_targeting_arcs,
                    sync_card_accessibility_nodes,
                )
                    .chain(),
            );
    }
}

/// Advances [`TabletopCardPhysics`] springs and synchronizes [`Transform`] pose and tap rotation.
pub fn step_card_physics_and_transforms(
    timestep: Res<TabletopTimeStep>,
    mut query: Query<(&mut Transform, &mut TabletopCardPhysics, &TapState)>,
) {
    let dt = timestep.dt_secs;
    let alpha = if dt.is_finite() && dt > 0.0 {
        (1.0 - (-18.0 * dt.min(0.05)).exp()).clamp(0.0, 1.0)
    } else {
        0.0
    };

    for (mut transform, mut physics, tap_state) in &mut query {
        physics.target_rotation = tap_state.target_rotation();
        physics.step(dt);
        if !transform.translation.x.is_finite() {
            transform.translation.x = 0.0;
        }
        if physics.current_height.is_finite() {
            transform.translation.y = physics.current_height;
        } else if !transform.translation.y.is_finite() {
            transform.translation.y = 0.0;
        }
        if !transform.translation.z.is_finite() {
            transform.translation.z = 0.0;
        }
        if !transform.scale.is_finite() {
            transform.scale = Vec3::ONE;
        }
        let current_rot = normalize_or_identity(transform.rotation);
        let target_rot = normalize_or_identity(physics.target_rotation);
        if alpha > 0.0 {
            let next_rot = normalize_or_identity(current_rot.slerp(target_rot, alpha));
            transform.rotation = if current_rot.angle_between(target_rot) < 1e-4 {
                target_rot
            } else {
                next_rot
            };
        } else {
            transform.rotation = current_rot;
        }
    }
}

/// Builds a headless Bevy `0.20.1` application configured with `MinimalPlugins`,
/// `StatesPlugin`, `TransformPlugin`, Avian `0.8.0` `PhysicsPlugins`, and [`TabletopEcsPlugin`].
///
/// Calls `finish()` and `cleanup()` so Avian's deferred resources initialize cleanly
/// before the first `app.update()`.
pub fn build_headless_ecs_tabletop_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        TransformPlugin,
        PhysicsPlugins::default(),
        TabletopEcsPlugin,
    ));
    app.finish();
    app.cleanup();
    app
}

/// Synchronizes public cards from a [`RedactedTableSnapshot`] into the Bevy ECS world
/// without creating duplicate entities for the same [`ObjectId`].
pub fn ingest_redacted_snapshot(world: &mut World, snapshot: &RedactedTableSnapshot) {
    let screen_state: TabletopScreenState = snapshot.session_phase.into();
    let turn_step: TurnStepState = snapshot.phase.into();

    if let Some(mut next_screen) = world.get_resource_mut::<NextState<TabletopScreenState>>() {
        next_screen.set(screen_state);
    }
    if let Some(mut next_step) = world.get_resource_mut::<NextState<TurnStepState>>() {
        next_step.set(turn_step);
    }

    let mut desired_cards: Vec<(CardView, CardZone, usize)> = Vec::new();
    for seat in &snapshot.seats {
        for (idx, card) in seat.battlefield.iter().enumerate() {
            desired_cards.push((card.clone(), CardZone::Battlefield, idx));
        }
        for (idx, card) in seat.command_zone.iter().enumerate() {
            desired_cards.push((card.clone(), CardZone::Command, idx));
        }
        for (idx, card) in seat.graveyard.iter().enumerate() {
            desired_cards.push((card.clone(), CardZone::Graveyard, idx));
        }
    }
    for (idx, card) in snapshot.exile_zone.iter().enumerate() {
        desired_cards.push((card.clone(), CardZone::Exile, idx));
    }

    let mut existing_by_id: BTreeMap<ObjectId, Entity> = BTreeMap::new();
    let mut q = world.query::<(Entity, &CardEntity)>();
    for (entity, card) in q.iter(world) {
        existing_by_id.insert(card.object_id, entity);
    }

    let mut seen_ids: BTreeSet<ObjectId> = BTreeSet::new();
    let mut updated_index: BTreeMap<ObjectId, Entity> = BTreeMap::new();

    for (view, zone, slot_index) in desired_cards {
        seen_ids.insert(view.object_id);
        let tap_state = if view.tapped {
            TapState::Tapped
        } else {
            TapState::Untapped
        };
        let is_commander = matches!(view.commander_status, CommanderStatus::Commander);
        let is_mana_source = !view.mana_production.is_empty();
        let is_targetable = zone == CardZone::Battlefield
            && matches!(
                view.kind,
                CardKind::Creature
                    | CardKind::Artifact
                    | CardKind::Enchantment
                    | CardKind::Planeswalker
                    | CardKind::Land
            );
        let rest_pos = slot_position(zone, view.controller, slot_index);

        if let Some(&entity) = existing_by_id.get(&view.object_id) {
            if let Some(mut card) = world.get_mut::<CardEntity>(entity) {
                card.oracle_name = view.name.clone();
                card.seat = view.controller;
                card.zone = zone;
            }
            if let Some(mut slot) = world.get_mut::<TabletopCardSlot>(entity) {
                slot.zone = zone;
                slot.seat = view.controller;
                slot.slot_index = slot_index;
                slot.rest_position = rest_pos;
            }
            if let Some(mut tap) = world.get_mut::<TapState>(entity) {
                *tap = tap_state;
            }
            sync_marker::<CommanderTag>(world, entity, is_commander);
            sync_marker::<ManaSourceTag>(world, entity, is_mana_source);
            sync_marker::<TargetableTag>(world, entity, is_targetable);
            updated_index.insert(view.object_id, entity);
        } else if existing_by_id.len() < MAX_TABLETOP_ENTITY_CAP as usize {
            let mut commands = world.commands();
            let entity = spawn_tabletop_card(
                &mut commands,
                CardEntity::from_card_view(&view, zone),
                TabletopCardSlot::new(zone, view.controller, slot_index, rest_pos),
                tap_state,
            );
            world.flush();
            sync_marker::<CommanderTag>(world, entity, is_commander);
            sync_marker::<ManaSourceTag>(world, entity, is_mana_source);
            sync_marker::<TargetableTag>(world, entity, is_targetable);
            existing_by_id.insert(view.object_id, entity);
            updated_index.insert(view.object_id, entity);
        }
    }

    for (object_id, entity) in existing_by_id {
        if !seen_ids.contains(&object_id) {
            let _ = world.despawn(entity);
        }
    }

    if let Some(mut index) = world.get_resource_mut::<CardEntityIndex>() {
        index.by_object_id = updated_index;
    }
}

/// Exports a sorted, serializable [`EcsTabletopSnapshot`] from the ECS world.
#[must_use]
pub fn export_ecs_snapshot(world: &mut World) -> EcsTabletopSnapshot {
    let screen_state = world
        .get_resource::<State<TabletopScreenState>>()
        .map_or(TabletopScreenState::default(), |s| *s.get());
    let turn_step = world
        .get_resource::<State<TurnStepState>>()
        .map_or(TurnStepState::default(), |s| *s.get());

    let mut entity_to_object_id: BTreeMap<Entity, ObjectId> = BTreeMap::new();
    let mut id_query = world.query::<(Entity, &CardEntity)>();
    for (entity, card) in id_query.iter(world) {
        entity_to_object_id.insert(entity, card.object_id);
    }

    let mut arc_targets: BTreeMap<Entity, ObjectId> = BTreeMap::new();
    let mut arc_query = world.query::<&TargetingArcEntity>();
    for arc in arc_query.iter(world) {
        if let Some(target_entity) = arc.target
            && let Some(&target_id) = entity_to_object_id.get(&target_entity)
        {
            arc_targets.insert(arc.source, target_id);
        }
    }

    let mut card_query = world.query::<(
        Entity,
        &CardEntity,
        &TapState,
        &CardHoverState,
        &CardFocusState,
        &TabletopCardPhysics,
        Has<CommanderTag>,
        Has<ManaSourceTag>,
        Has<TargetableTag>,
    )>();

    let mut cards: Vec<EcsCardSnapshot> = card_query
        .iter(world)
        .map(
            |(
                entity,
                card,
                tap,
                hover,
                focus,
                physics,
                is_commander,
                is_mana_source,
                is_targetable,
            )| EcsCardSnapshot {
                object_id: card.object_id,
                oracle_name: card.oracle_name.clone(),
                seat: card.seat,
                zone: card.zone,
                tap_state: *tap,
                hover_state: *hover,
                focus_state: *focus,
                is_commander,
                is_mana_source,
                is_targetable,
                height_tenths_mm: if physics.current_height.is_finite() {
                    (physics.current_height * 10_000.0)
                        .round()
                        .clamp(i32::MIN as f32, i32::MAX as f32) as i32
                } else {
                    0
                },
                arc_target_object_id: arc_targets.get(&entity).copied(),
            },
        )
        .collect();

    cards.sort_by_key(|c| c.object_id);

    EcsTabletopSnapshot {
        screen_state,
        turn_step,
        cards,
    }
}

/// Computes a deterministic 64-bit FNV-1a digest over the canonical [`EcsTabletopSnapshot`].
#[must_use]
pub fn ecs_snapshot_digest(world: &mut World) -> u64 {
    let snapshot = export_ecs_snapshot(world);
    let encoded = serde_json::to_vec(&snapshot).unwrap_or_default();
    fnv1a_64(&encoded)
}

fn slot_position(zone: CardZone, seat: PlayerId, slot_index: usize) -> Vec3 {
    let x = (slot_index as f32) * (CARD_WIDTH * 1.25);
    let seat_z = (seat.0 as f32) * 0.28;
    let zone_offset_z = match zone {
        CardZone::Battlefield => 0.0,
        CardZone::Command => -0.14,
        CardZone::Graveyard => -0.22,
        CardZone::Exile => -0.30,
        CardZone::Hand => 0.14,
        CardZone::Library => 0.22,
        CardZone::Stack => 0.07,
    };
    Vec3::new(x, 0.0, seat_z + zone_offset_z)
}

fn sync_marker<T: bevy::ecs::component::Component + Default>(
    world: &mut World,
    entity: Entity,
    present: bool,
) {
    let Ok(mut entity_mut) = world.get_entity_mut(entity) else {
        return;
    };
    if present {
        if !entity_mut.contains::<T>() {
            entity_mut.insert(T::default());
        }
    } else if entity_mut.contains::<T>() {
        entity_mut.remove::<T>();
    }
}
