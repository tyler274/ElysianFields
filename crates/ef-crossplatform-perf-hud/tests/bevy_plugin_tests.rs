#![cfg(feature = "bevy-plugin")]
#![forbid(unsafe_code)]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::diagnostic::DiagnosticsStore;
use ef_crossplatform_perf_hud::bevy_plugin::{
    CrossplatformPerfHudBevyPlugin, CrossplatformPerfHudState, DIAG_PERF_ARENA_USAGE_PCT,
    DIAG_PERF_DRAW_CALLS, DIAG_PERF_FRAME_US, DIAG_PERF_NETWORK_RTT_MS, DIAG_PERF_P95_FRAME_US,
    DIAG_PERF_WASM_HEAP_MB, PerfHudRoot, PerfHudTierBadge, RecordPerfFrameEvent,
    SetPerfThermalStateEvent, UpdatePerfWasmHeapEvent,
};
use ef_crossplatform_perf_hud::{FrameSample, ThermalState};

#[test]
fn perf_hud_plugin_records_diagnostics_and_handles_thermal_pressure() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, CrossplatformPerfHudBevyPlugin));
    app.update();

    assert_eq!(
        app.world_mut()
            .query::<&PerfHudRoot>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&PerfHudTierBadge>()
            .iter(app.world())
            .count(),
        1
    );

    let store = app.world().resource::<DiagnosticsStore>();
    for path in [
        &DIAG_PERF_FRAME_US,
        &DIAG_PERF_P95_FRAME_US,
        &DIAG_PERF_DRAW_CALLS,
        &DIAG_PERF_ARENA_USAGE_PCT,
        &DIAG_PERF_NETWORK_RTT_MS,
        &DIAG_PERF_WASM_HEAP_MB,
    ] {
        assert!(store.get(path).is_some());
    }

    app.world_mut().write_message(RecordPerfFrameEvent {
        sample: FrameSample {
            frame_us: 7_200,
            draw_calls: 1_100,
            hologram_summons: 8,
            network_rtt_ms: 24,
        },
    });
    app.world_mut()
        .write_message(UpdatePerfWasmHeapEvent { used_mb: 128 });
    app.world_mut().write_message(SetPerfThermalStateEvent {
        state: ThermalState::Serious,
    });
    app.update();

    let state = app.world().resource::<CrossplatformPerfHudState>();
    assert_eq!(state.latest_frame_us, 7_200);
    assert_eq!(state.snapshot.wasm_heap_used_mb, 128);
    assert_eq!(state.snapshot.thermal_state, ThermalState::Serious);
    assert!(state.diagnostics_published >= 2);
    assert!(state.tier_label().is_ascii());
    assert!(state.metrics_label().is_ascii());
}
