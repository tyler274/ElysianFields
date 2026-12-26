//! Headless Bevy 0.20.1 ECS-first tabletop plugin for Elysian Fields.
//!
//! Provides idiomatic ECS components, `avian3d 0.8.0` kinematic card colliders
//! with spring-damped hover/lift/slam physics, `bevy_state` screen and 12-step
//! turn phase state machines, `Observer`-driven `bevy_picking` interactions,
//! `bevy_curve` cubic Bezier targeting arcs, and `bevy_a11y` / `accesskit`
//! accessibility synchronization without requiring a GPU or windowing backend.

#![forbid(unsafe_code)]

pub mod a11y;
pub mod arc;
pub mod components;
pub mod events;
pub mod plugin;
pub mod states;

pub use a11y::{build_card_a11y_node, sync_card_accessibility_nodes};
pub use arc::{
    DEFAULT_ARC_APEX, DEFAULT_ARC_SAMPLES, TargetingArcSampleData, TargetingArcSamples,
    arc_control_points, sample_cubic_bezier_arc, sync_targeting_arcs,
};
pub use components::{
    CARD_HEIGHT, CARD_THICKNESS, CARD_WIDTH, CardEntity, CardFocusState, CardHoverState, CardZone,
    CommanderTag, DEFAULT_HOVER_LIFT, DEFAULT_SLAM_IMPULSE, DEFAULT_SPRING_DAMPING,
    DEFAULT_SPRING_STIFFNESS, MAX_PHYSICS_DT, ManaSourceTag, TabletopCardPhysics, TabletopCardSlot,
    TabletopError, TapState, TargetableTag, TargetingArcEntity, TargetingSource,
    spawn_tabletop_card,
};
pub use events::{
    CardClicked, CardDragStarted, CardDroppedOnTarget, CardHovered, InteractionRecord,
    InteractionRecordKind, TabletopInteractionLog, bridge_pointer_click, bridge_pointer_drag_drop,
    bridge_pointer_drag_start, bridge_pointer_out, bridge_pointer_over, on_card_clicked,
    on_card_drag_started, on_card_dropped_on_target, on_card_hovered,
};
pub use plugin::{
    CardEntityIndex, EcsCardSnapshot, EcsTabletopSnapshot, TabletopEcsPlugin, TabletopTimeStep,
    build_headless_ecs_tabletop_app, ecs_snapshot_digest, export_ecs_snapshot,
    ingest_redacted_snapshot, step_card_physics_and_transforms,
};
pub use states::{TabletopScreenState, TurnStepState};
