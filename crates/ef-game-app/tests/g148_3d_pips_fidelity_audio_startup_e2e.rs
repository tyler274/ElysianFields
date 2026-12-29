#![forbid(unsafe_code)]

use ef_bevy_renderer::{SPEED_OF_SOUND_MPS, VisualFidelityFrameUniforms, VisualFidelityInput};
use ef_game_app::{
    LiveTabletopServicesPlugin, SpatialAudioStartupState, build_live_tabletop_services_app,
    compute_thunder_delay_ms_finite,
};

#[test]
fn live_tabletop_services_plugin_registers_idempotently_and_syncs_343_mps() {
    let mut app = build_live_tabletop_services_app();
    // Adding plugin a second time must remain safe and idempotent.
    app.add_plugins(LiveTabletopServicesPlugin);
    app.update();

    assert!(
        app.world()
            .contains_resource::<VisualFidelityFrameUniforms>()
    );
    assert!(app.world().contains_resource::<SpatialAudioStartupState>());

    {
        let mut input = app.world_mut().resource_mut::<VisualFidelityInput>();
        input.thunder_distance_m = 343.0;
        input.rain_intensity = 0.75;
    }
    app.update();

    let uniforms = app.world().resource::<VisualFidelityFrameUniforms>();
    let audio = app.world().resource::<SpatialAudioStartupState>();
    assert!((audio.speed_of_sound_mps - SPEED_OF_SOUND_MPS).abs() < 1.0e-3);
    assert!((audio.thunder_delay_ms - 1_000.0).abs() < 1.0e-2);
    assert!((audio.thunder_delay_ms - uniforms.weather.thunder_delay_ms).abs() < 1.0e-4);
    assert!((audio.thunder_distance_m - 343.0).abs() < 1.0e-1);
    assert!(audio.sync_ticks >= 2);
    assert_ne!(audio.last_digest, 0);

    // Extreme non-finite inputs clamp cleanly to finite values.
    for bad in [f32::NAN, f32::INFINITY, -f32::INFINITY, 1.0e25_f32, -50.0] {
        let d = compute_thunder_delay_ms_finite(bad);
        assert!(d.is_finite() && d >= 0.0);
        app.world_mut()
            .resource_mut::<VisualFidelityInput>()
            .thunder_distance_m = bad;
        app.update();
        let state = app.world().resource::<SpatialAudioStartupState>();
        assert!(state.thunder_delay_ms.is_finite() && state.thunder_delay_ms >= 0.0);
        assert!(state.thunder_distance_m.is_finite() && state.thunder_distance_m >= 0.0);
    }
}
