#![forbid(unsafe_code)]
//! Headless-runnable Bevy `0.20.1` plugin mounting [`Tabletop3dRuntimePlugin`],
//! [`EfRendererPlugin`], AccessKit HUD snapshots, and unified input routing.

use bevy::MinimalPlugins;
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy::prelude::{App, MessageWriter, Plugin, Res, ResMut, Resource, Update};
use bevy::state::app::StatesPlugin;
use ef_bevy_renderer::{DoubleBufferedExtractor, EfRendererPlugin, HardwareExecutionLabel};
use ef_bevy_table_3d::{BudgetTelemetryResource, ClarityTransitionState, Tabletop3dRuntimePlugin};
use ef_render_viewport_plan::PlatformRenderTarget;

use crate::a11y::AccessKitHudSnapshot;
use crate::dto::{
    BridgeActionIntent, BridgeFrameState, BridgeInputQueue, BridgeIntentQueue, BridgeTelemetry,
    PointerHitboxTable,
};
use crate::input::BridgeInputRouter;

/// Configuration for [`LiveWindowBridgePlugin`].
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct LiveWindowBridgeConfig {
    /// Render target envelope passed to [`EfRendererPlugin`].
    pub render_target: PlatformRenderTarget,
    /// Explicit hardware classification label passed to [`EfRendererPlugin`].
    pub hardware_label: HardwareExecutionLabel,
    /// Maximum retained intents inside [`BridgeIntentQueue`].
    pub max_retained_intents: usize,
}

impl Default for LiveWindowBridgeConfig {
    fn default() -> Self {
        Self {
            render_target: PlatformRenderTarget::DesktopHardwareRt,
            hardware_label: HardwareExecutionLabel::HeadlessCi,
            max_retained_intents: crate::dto::DEFAULT_MAX_RETAINED_INTENTS,
        }
    }
}

/// Bevy `0.20.1` plugin integrating tabletop 3D simulation, renderer extraction,
/// AccessKit `0.24.1` HUD snapshots, and cross-device `0 ms`-skip input routing.
///
/// Runs cleanly in headless `App::new()` CI environments (without `RenderApp` or
/// platform windowing crates) as well as full windowed desktop and Wasm builds.
#[derive(Debug, Default, Clone)]
pub struct LiveWindowBridgePlugin {
    /// Renderer and queue configuration applied at plugin registration time.
    pub config: LiveWindowBridgeConfig,
}

impl LiveWindowBridgePlugin {
    /// Creates a plugin configured for a specific target and hardware execution label.
    #[must_use]
    pub fn for_target(
        render_target: PlatformRenderTarget,
        hardware_label: HardwareExecutionLabel,
    ) -> Self {
        Self {
            config: LiveWindowBridgeConfig {
                render_target,
                hardware_label,
                ..LiveWindowBridgeConfig::default()
            },
        }
    }
}

impl Plugin for LiveWindowBridgePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<Tabletop3dRuntimePlugin>() {
            app.add_plugins(Tabletop3dRuntimePlugin);
        }
        if !app.is_plugin_added::<EfRendererPlugin>() {
            app.add_plugins(EfRendererPlugin::for_target(
                self.config.render_target,
                self.config.hardware_label,
            ));
        }

        let initial_frame = BridgeFrameState::default();
        let initial_hitboxes =
            PointerHitboxTable::stacked_defaults(initial_frame.legal_actions.len());

        app.insert_resource(self.config.clone())
            .insert_resource(initial_frame)
            .insert_resource(initial_hitboxes)
            .init_resource::<BridgeInputQueue>()
            .insert_resource(BridgeIntentQueue::new(self.config.max_retained_intents))
            .init_resource::<BridgeInputRouter>()
            .init_resource::<AccessKitHudSnapshot>()
            .init_resource::<BridgeTelemetry>()
            .add_message::<BridgeActionIntent>()
            .add_systems(
                Update,
                (
                    drain_bridge_inputs,
                    sync_bridge_clarity_to_tabletop,
                    rebuild_accesskit_hud_snapshot,
                    update_bridge_telemetry,
                )
                    .chain(),
            );
    }
}

/// Builds a ready-to-tick headless Bevy `0.20.1` application with `MinimalPlugins`,
/// `StatesPlugin`, and [`LiveWindowBridgePlugin`].
pub fn build_headless_window_bridge_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        LiveWindowBridgePlugin::default(),
    ));
    app
}

/// Step 1: Drains queued keyboard/gamepad/pointer/touch/assist inputs into typed intents.
#[allow(clippy::too_many_arguments)]
pub fn drain_bridge_inputs(
    mut input_queue: ResMut<BridgeInputQueue>,
    mut router: ResMut<BridgeInputRouter>,
    mut frame: ResMut<BridgeFrameState>,
    hitboxes: Res<PointerHitboxTable>,
    mut intent_queue: ResMut<BridgeIntentQueue>,
    mut intent_bus: MessageWriter<BridgeActionIntent>,
    mut telemetry: ResMut<BridgeTelemetry>,
) {
    while let Some(event) = input_queue.pop_front() {
        match router.route(event, &mut frame, &hitboxes, &mut telemetry) {
            Ok(Some(intent)) => {
                intent_bus.write(intent.clone());
                intent_queue.push(intent);
                telemetry.intents_emitted = telemetry.intents_emitted.saturating_add(1);
            }
            Ok(None) => {}
            Err(err) => {
                frame.status_message = format!("Input rejected: {err}");
                frame.mark_dirty();
            }
        }
    }
}

/// Step 2: Reflects bridge frame state transitions into `ef-bevy-table-3d` clarity state.
pub fn sync_bridge_clarity_to_tabletop(
    frame: Res<BridgeFrameState>,
    mut clarity: ResMut<ClarityTransitionState>,
) {
    if frame.flags.flat_tactical_clarity {
        clarity.progress = 1.0;
    } else if !clarity.progress.is_finite() || clarity.progress <= 0.0 {
        clarity.progress = 0.01;
    }
}

/// Step 3: Rebuilds the AccessKit `0.24.1` HUD tree whenever frame state is dirty.
pub fn rebuild_accesskit_hud_snapshot(
    mut frame: ResMut<BridgeFrameState>,
    mut snapshot: ResMut<AccessKitHudSnapshot>,
    mut telemetry: ResMut<BridgeTelemetry>,
) {
    if !frame.a11y_dirty {
        return;
    }
    frame.clamp_focus();
    snapshot.rebuild_from(&frame);
    frame.a11y_dirty = false;
    telemetry.a11y_rebuilds = telemetry.a11y_rebuilds.saturating_add(1);
}

/// Step 4: Updates monotonic bridge frame telemetry and mirrors upstream plugin counters.
pub fn update_bridge_telemetry(
    mut frame: ResMut<BridgeFrameState>,
    mut telemetry: ResMut<BridgeTelemetry>,
    tabletop_budget: Option<Res<BudgetTelemetryResource>>,
    extractor: Option<Res<DoubleBufferedExtractor>>,
) {
    frame.frame_index = frame.frame_index.saturating_add(1);
    telemetry.bridge_ticks = telemetry.bridge_ticks.saturating_add(1);
    if let Some(budget) = tabletop_budget {
        telemetry.tabletop_sync_ticks = budget.sync_ticks;
    }
    if let Some(ext) = extractor {
        telemetry.renderer_swaps = ext.swap_count();
    }
}
