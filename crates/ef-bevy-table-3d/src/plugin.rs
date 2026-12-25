//! Headless Bevy `0.20.1` plugin wiring resources, messages, and chained tabletop systems.

use bevy::MinimalPlugins;
use bevy::ecs::schedule::{ApplyDeferred, IntoScheduleConfigs};
use bevy::prelude::{App, Plugin, Update};
use bevy::state::app::StatesPlugin;

use crate::resources::{
    BudgetTelemetryResource, ClarityTransitionState, CommanderCameraRig, PendingTableFrame,
    RuntimeTimeStep, TabletopClusterIndex, TabletopSyncEvent, VfxTriggerQueue,
};
use crate::systems::{
    advance_clarity_transition, step_hero_rig_and_camera, sync_arena_frame_to_ecs,
    update_budget_telemetry,
};

/// Headless Bevy `0.20.1` plugin powering 3D card model sync, 150 ms clarity transitions,
/// hero rig playback, damped 1v1/4p camera framing, and density budget telemetry.
#[derive(Debug, Default, Clone, Copy)]
pub struct Tabletop3dRuntimePlugin;

impl Plugin for Tabletop3dRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingTableFrame>()
            .init_resource::<ClarityTransitionState>()
            .init_resource::<CommanderCameraRig>()
            .init_resource::<BudgetTelemetryResource>()
            .init_resource::<RuntimeTimeStep>()
            .init_resource::<VfxTriggerQueue>()
            .init_resource::<TabletopClusterIndex>()
            .add_message::<TabletopSyncEvent>()
            .add_systems(
                Update,
                (
                    sync_arena_frame_to_ecs,
                    ApplyDeferred,
                    advance_clarity_transition,
                    step_hero_rig_and_camera,
                    update_budget_telemetry,
                )
                    .chain(),
            );
    }
}

/// Builds a ready-to-tick headless Bevy `0.20.1` application with `MinimalPlugins`,
/// `StatesPlugin`, and [`Tabletop3dRuntimePlugin`].
pub fn build_headless_tabletop_3d_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, Tabletop3dRuntimePlugin));
    app
}
