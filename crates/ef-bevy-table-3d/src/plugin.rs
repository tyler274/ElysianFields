//! Headless Bevy `0.20.1` plugin wiring resources, messages, and chained tabletop systems.

use bevy::MinimalPlugins;
use bevy::ecs::schedule::{ApplyDeferred, IntoScheduleConfigs};
use bevy::prelude::{App, Plugin, SystemSet, Update};
use bevy::state::app::StatesPlugin;

use crate::resources::{
    BudgetTelemetryResource, ClarityTransitionState, CommanderCameraRig, PendingTableFrame,
    RuntimeTimeStep, TabletopClusterIndex, TabletopSyncEvent, VfxTriggerQueue,
};
use crate::swarm_bridge::sync_swarm_badge_adapters_to_clusters;
use crate::systems::{
    advance_clarity_transition, step_hero_rig_and_camera, sync_arena_frame_to_ecs,
    update_budget_telemetry,
};
use crate::weather_gem_bridge::{
    TabletopWeatherGemOutputs, TabletopWeatherGemState, sync_tabletop_weather_gem_fx,
};

/// Ordered `Update` stages ensuring deferred entity promotions flush cleanly before PBR sync
/// and before clarity/rig/telemetry updates run.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tabletop3dScheduleSet {
    /// Arena frame ingest and `SwarmBadgeAdapter` -> cluster promotion (with `ApplyDeferred`).
    Sync,
    /// Optional 3D PBR face-spec, token fan, and gizmo synchronization stage.
    Scene3d,
    /// Clarity transition easing, hero rig/camera stepping, and budget telemetry.
    PostSync,
}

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
            .init_resource::<TabletopWeatherGemState>()
            .init_resource::<TabletopWeatherGemOutputs>()
            .add_message::<TabletopSyncEvent>()
            .configure_sets(
                Update,
                (
                    Tabletop3dScheduleSet::Sync,
                    Tabletop3dScheduleSet::Scene3d,
                    Tabletop3dScheduleSet::PostSync,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    sync_arena_frame_to_ecs,
                    ApplyDeferred,
                    sync_swarm_badge_adapters_to_clusters,
                    ApplyDeferred,
                    sync_tabletop_weather_gem_fx,
                )
                    .chain()
                    .in_set(Tabletop3dScheduleSet::Sync),
            )
            .add_systems(
                Update,
                (
                    advance_clarity_transition,
                    step_hero_rig_and_camera,
                    update_budget_telemetry,
                )
                    .chain()
                    .in_set(Tabletop3dScheduleSet::PostSync),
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
