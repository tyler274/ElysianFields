#![cfg(feature = "bevy-plugin")]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::diagnostic::DiagnosticsStore;
use ef_arena_telemetry_hud::ColorVisionProfile;
use ef_arena_telemetry_hud::bevy_plugin::{
    ArenaTelemetryHudBevyPlugin, DIAG_DRAW_CALLS, DIAG_HESITATION_SECS, DIAG_MIN_CONTRAST_X100,
    DIAG_TOKEN_COUNT, SetColorVisionProfileEvent, TelemetryHudRoot, TelemetryHudState,
    TelemetryManaTokenRow, UpdateTelemetryInputsEvent,
};

#[test]
fn telemetry_hud_plugin_registers_diagnostics_and_updates_feathers_ui() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ArenaTelemetryHudBevyPlugin));
    app.update();

    assert_eq!(
        app.world_mut()
            .query::<&TelemetryHudRoot>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&TelemetryManaTokenRow>()
            .iter(app.world())
            .count(),
        6
    );

    let store = app.world().resource::<DiagnosticsStore>();
    assert!(store.get(&DIAG_TOKEN_COUNT).is_some());
    assert!(store.get(&DIAG_DRAW_CALLS).is_some());
    assert!(store.get(&DIAG_MIN_CONTRAST_X100).is_some());
    assert!(store.get(&DIAG_HESITATION_SECS).is_some());

    // Switch to HighContrast and dense 900-token swarm.
    app.world_mut().write_message(SetColorVisionProfileEvent {
        profile: ColorVisionProfile::HighContrast,
    });
    app.world_mut().write_message(UpdateTelemetryInputsEvent {
        token_count: 900,
        hesitation_secs: 45,
    });
    app.update();

    let state = app.world().resource::<TelemetryHudState>();
    assert_eq!(state.profile, ColorVisionProfile::HighContrast);
    assert_eq!(state.token_count, 900);
    assert!(state.report.min_contrast_ratio_x100 >= 700);
    assert!(state.diagnostics_published >= 2);
}
