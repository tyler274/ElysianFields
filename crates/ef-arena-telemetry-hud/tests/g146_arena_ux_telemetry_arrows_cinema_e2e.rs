//! G146 E2E coverage for `ef-arena-telemetry-hud`: bounded token counts,
//! hesitation clamping, and deterministic showcase digest parity.

#![forbid(unsafe_code)]

use ef_arena_telemetry_hud::{
    ColorVisionProfile, MAX_SUPPORTED_HESITATION_SECS, MAX_SUPPORTED_TOKEN_COUNT,
    TelemetryHudError, build_arena_telemetry_hud, run_arena_telemetry_hud_showcase,
};

#[test]
fn telemetry_hud_enforces_bounds_and_determinism() {
    assert!(matches!(
        build_arena_telemetry_hud(ColorVisionProfile::Standard, 0, 10),
        Err(TelemetryHudError::InvalidTokenCount { .. })
    ));
    assert!(matches!(
        build_arena_telemetry_hud(
            ColorVisionProfile::Standard,
            MAX_SUPPORTED_TOKEN_COUNT + 1,
            10,
        ),
        Err(TelemetryHudError::InvalidTokenCount { .. })
    ));
    assert!(matches!(
        build_arena_telemetry_hud(
            ColorVisionProfile::Standard,
            100,
            MAX_SUPPORTED_HESITATION_SECS + 1,
        ),
        Err(TelemetryHudError::InvalidHesitationSecs { .. })
    ));

    let a = run_arena_telemetry_hud_showcase();
    let b = run_arena_telemetry_hud_showcase();
    assert_eq!(a.digest, b.digest);
    assert!(a.hud_lod_telemetry.estimated_draw_calls <= a.hud_lod_telemetry.draw_call_budget);
    assert!(a.hud_lod_telemetry.clarity_transition_secs.is_finite());
}
