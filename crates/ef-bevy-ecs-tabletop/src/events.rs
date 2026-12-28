//! Bevy `Observer`-driven card interaction events and `bevy_picking` bridges.

use std::collections::VecDeque;

use bevy::ecs::entity::Entity;
use bevy::ecs::event::EntityEvent;
use bevy::ecs::observer::On;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, ResMut};
use bevy::math::Vec3;
use bevy::picking::events::{
    PointerClick, PointerDragDrop, PointerDragStart, PointerOut, PointerOver,
};
use bevy::transform::components::Transform;

use crate::arc::{DEFAULT_ARC_APEX, DEFAULT_ARC_SAMPLES};
use crate::components::{
    CardFocusState, CardHoverState, TabletopCardPhysics, TapState, TargetableTag,
    TargetingArcEntity, TargetingSource, finite_or_zero,
};

/// Maximum number of interaction audit records retained in [`TabletopInteractionLog`].
pub const MAX_INTERACTION_LOG_LEN: usize = 128;

/// Entity event fired when a pointer enters or leaves a tabletop card.
#[derive(EntityEvent, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardHovered {
    /// Target card entity.
    pub entity: Entity,
    /// `true` when hovered, `false` when the pointer exited.
    pub hovered: bool,
}

/// Entity event fired when a tabletop card is clicked/activated.
#[derive(EntityEvent, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardClicked {
    /// Target card entity.
    pub entity: Entity,
    /// When `true`, toggles [`TapState`] and triggers a tabletop slam pulse.
    pub toggle_tap: bool,
}

/// Entity event fired when a pointer drag begins on a tabletop card.
#[derive(EntityEvent, Debug, Clone, Copy, PartialEq)]
pub struct CardDragStarted {
    /// Source card entity being dragged.
    pub entity: Entity,
    /// World-space drag origin position.
    pub origin: Vec3,
}

/// Entity event fired when a dragged card or targeting arrow is dropped onto a target entity.
#[derive(EntityEvent, Debug, Clone, Copy, PartialEq)]
pub struct CardDroppedOnTarget {
    /// Source card entity initiating the drop.
    pub entity: Entity,
    /// Candidate target entity underneath the pointer at drop time.
    pub target: Entity,
    /// World-space drop position.
    pub drop_position: Vec3,
}

/// Classification of an audited tabletop interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionRecordKind {
    /// Hover entered or exited.
    Hovered,
    /// Card clicked/focused.
    Clicked,
    /// Drag started.
    DragStarted,
    /// Dropped onto a legal [`TargetableTag`] entity.
    DroppedAccepted,
    /// Dropped onto an entity lacking [`TargetableTag`].
    DroppedRejected,
}

/// Single deterministic interaction record stored in [`TabletopInteractionLog`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InteractionRecord {
    /// Kind of interaction observed.
    pub kind: InteractionRecordKind,
    /// Originating card entity.
    pub source: Entity,
    /// Optional target entity (present on drop events).
    pub target: Option<Entity>,
}

/// Bounded ring buffer of observed tabletop interactions for tests and telemetry.
#[derive(Resource, Debug, Default, Clone)]
pub struct TabletopInteractionLog {
    records: VecDeque<InteractionRecord>,
}

impl TabletopInteractionLog {
    /// Records an interaction, evicting the oldest entries if full.
    pub fn push(&mut self, record: InteractionRecord) {
        while self.records.len() >= MAX_INTERACTION_LOG_LEN {
            let _ = self.records.pop_front();
        }
        self.records.push_back(record);
    }

    /// Returns all retained records oldest-first.
    #[must_use]
    pub fn records(&self) -> &VecDeque<InteractionRecord> {
        &self.records
    }

    /// Clears all retained records.
    pub fn clear(&mut self) {
        self.records.clear();
    }
}

/// Observer updating [`CardHoverState`] and spring lift target when [`CardHovered`] fires.
pub fn on_card_hovered(
    event: On<CardHovered>,
    mut cards: Query<(&mut CardHoverState, Option<&mut TabletopCardPhysics>)>,
    mut log: ResMut<TabletopInteractionLog>,
) {
    let entity = event.entity;
    let Ok((mut hover, physics)) = cards.get_mut(entity) else {
        return;
    };

    if event.hovered {
        if *hover != CardHoverState::Dragged {
            *hover = CardHoverState::Hovered;
            if let Some(mut p) = physics {
                p.request_lift();
            }
        }
    } else if *hover == CardHoverState::Hovered {
        *hover = CardHoverState::Idle;
        if let Some(mut p) = physics {
            p.request_rest();
        }
    }

    log.push(InteractionRecord {
        kind: InteractionRecordKind::Hovered,
        source: entity,
        target: None,
    });
}

/// Observer updating exclusive [`CardFocusState`] and optional [`TapState`] on [`CardClicked`].
pub fn on_card_clicked(
    event: On<CardClicked>,
    mut cards: Query<(
        Entity,
        &mut CardFocusState,
        Option<&mut TapState>,
        Option<&mut TabletopCardPhysics>,
    )>,
    mut log: ResMut<TabletopInteractionLog>,
) {
    let clicked_entity = event.entity;
    if !cards.contains(clicked_entity) {
        return;
    }

    for (entity, mut focus, tap, physics) in &mut cards {
        if entity == clicked_entity {
            *focus = CardFocusState::Focused;
            if event.toggle_tap
                && let Some(mut tap_state) = tap
            {
                let next_tap = tap_state.toggle();
                if let Some(mut p) = physics {
                    p.target_rotation = next_tap.target_rotation();
                    p.trigger_slam();
                }
            }
        } else if *focus == CardFocusState::Focused {
            *focus = CardFocusState::Unfocused;
        }
    }

    log.push(InteractionRecord {
        kind: InteractionRecordKind::Clicked,
        source: clicked_entity,
        target: None,
    });
}

/// Query tuple shared by card drag-start and drop observers.
type CardInteractionQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut CardHoverState,
        Option<&'static mut TabletopCardPhysics>,
        Option<&'static mut TargetingSource>,
        Option<&'static Transform>,
    ),
>;

/// Observer marking a card dragged, attaching [`TargetingSource`], and ensuring one canonical
/// [`TargetingArcEntity`] exists for the dragged source card.
pub fn on_card_drag_started(
    event: On<CardDragStarted>,
    mut commands: Commands,
    mut cards: CardInteractionQuery<'_, '_>,
    mut arcs: Query<&mut TargetingArcEntity>,
    mut log: ResMut<TabletopInteractionLog>,
) {
    let source = event.entity;
    let Ok((mut hover, physics, targeting, transform)) = cards.get_mut(source) else {
        return;
    };

    *hover = CardHoverState::Dragged;
    if let Some(mut p) = physics {
        p.request_drag_lift();
    }

    let origin = if event.origin.is_finite() {
        event.origin
    } else {
        transform.map_or(Vec3::ZERO, |tf| finite_or_zero(tf.translation))
    };

    if let Some(mut src) = targeting {
        src.target_entity = None;
        src.pointer_position = Some(origin);
    } else {
        commands
            .entity(source)
            .insert(TargetingSource::new(Some(origin)));
    }

    let mut found_existing = false;
    for mut arc in &mut arcs {
        if arc.source == source {
            arc.target = None;
            arc.start = origin;
            arc.end = origin;
            found_existing = true;
            break;
        }
    }
    if !found_existing {
        commands.spawn(TargetingArcEntity::new(
            source,
            None,
            origin,
            origin,
            DEFAULT_ARC_APEX,
            DEFAULT_ARC_SAMPLES,
        ));
    }

    log.push(InteractionRecord {
        kind: InteractionRecordKind::DragStarted,
        source,
        target: None,
    });
}

/// Observer resolving a drag-drop targeting attempt, validating [`TargetableTag`],
/// updating [`TargetingSource`], slamming the source card, and updating its canonical arc.
pub fn on_card_dropped_on_target(
    event: On<CardDroppedOnTarget>,
    mut commands: Commands,
    mut sources: CardInteractionQuery<'_, '_>,
    targets: Query<Option<&Transform>, bevy::ecs::query::With<TargetableTag>>,
    mut arcs: Query<&mut TargetingArcEntity>,
    mut log: ResMut<TabletopInteractionLog>,
) {
    let source = event.entity;
    let target = event.target;

    let Ok((mut hover, physics, targeting, source_tf)) = sources.get_mut(source) else {
        return;
    };

    *hover = CardHoverState::Idle;
    if let Some(mut p) = physics {
        p.trigger_slam();
    }

    let start = source_tf.map_or(Vec3::ZERO, |tf| finite_or_zero(tf.translation));
    let legal_target = targets.get(target).ok();

    if let Some(target_tf) = legal_target {
        let end = target_tf.map_or_else(
            || finite_or_zero(event.drop_position),
            |tf| finite_or_zero(tf.translation),
        );

        if let Some(mut src) = targeting {
            src.target_entity = Some(target);
            src.pointer_position = Some(end);
        } else {
            let mut src = TargetingSource::new(Some(end));
            src.target_entity = Some(target);
            commands.entity(source).insert(src);
        }

        let mut found_existing = false;
        for mut arc in &mut arcs {
            if arc.source == source {
                arc.target = Some(target);
                arc.start = start;
                arc.end = end;
                found_existing = true;
                break;
            }
        }
        if !found_existing {
            commands.spawn(TargetingArcEntity::new(
                source,
                Some(target),
                start,
                end,
                DEFAULT_ARC_APEX,
                DEFAULT_ARC_SAMPLES,
            ));
        }

        log.push(InteractionRecord {
            kind: InteractionRecordKind::DroppedAccepted,
            source,
            target: Some(target),
        });
    } else {
        if let Some(mut src) = targeting {
            src.target_entity = None;
            src.pointer_position = None;
        }
        log.push(InteractionRecord {
            kind: InteractionRecordKind::DroppedRejected,
            source,
            target: Some(target),
        });
    }
}

/// Bridges `bevy_picking`'s [`PointerOver`] event to [`CardHovered`].
pub fn bridge_pointer_over(event: On<PointerOver>, mut commands: Commands) {
    commands.trigger(CardHovered {
        entity: event.entity,
        hovered: true,
    });
}

/// Bridges `bevy_picking`'s [`PointerOut`] event to [`CardHovered`].
pub fn bridge_pointer_out(event: On<PointerOut>, mut commands: Commands) {
    commands.trigger(CardHovered {
        entity: event.entity,
        hovered: false,
    });
}

/// Bridges `bevy_picking`'s [`PointerClick`] event to [`CardClicked`].
pub fn bridge_pointer_click(event: On<PointerClick>, mut commands: Commands) {
    commands.trigger(CardClicked {
        entity: event.entity,
        toggle_tap: false,
    });
}

/// Bridges `bevy_picking`'s [`PointerDragStart`] event to [`CardDragStarted`].
pub fn bridge_pointer_drag_start(event: On<PointerDragStart>, mut commands: Commands) {
    commands.trigger(CardDragStarted {
        entity: event.entity,
        origin: event.hit.position.map_or(Vec3::ZERO, finite_or_zero),
    });
}

/// Bridges `bevy_picking`'s [`PointerDragDrop`] event to [`CardDroppedOnTarget`].
pub fn bridge_pointer_drag_drop(event: On<PointerDragDrop>, mut commands: Commands) {
    commands.trigger(CardDroppedOnTarget {
        entity: event.dropped,
        target: event.entity,
        drop_position: event.hit.position.map_or(Vec3::ZERO, finite_or_zero),
    });
}
