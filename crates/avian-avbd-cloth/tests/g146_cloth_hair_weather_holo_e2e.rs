#![forbid(unsafe_code)]
//! G146 120 Hz AVBD cloth / wet-hosiery coupling stability and NaN/Inf safety
//! E2E suite for `avian-avbd-cloth`.

use avian_avbd_cloth::{
    DEFAULT_FIXED_DT, DEFAULT_FIXED_HZ, MAX_TIMESTAMP_GAP_SECS, WetHosieryCouplingParams,
    compute_garter_tension_n, compute_skindentation_depth_m, compute_wet_effective_mass_kg,
    compute_wet_hosiery_response, compute_wet_jiggle_damping,
};
use bevy_weather_core::CharacterWetnessState;

#[test]
fn g146_avbd_fixed_step_and_wet_hosiery_coupling_stay_finite() {
    assert!((DEFAULT_FIXED_HZ - 120.0).abs() < 1e-4);
    assert!((DEFAULT_FIXED_DT - (1.0 / 120.0)).abs() < 1e-6);
    const {
        assert!(MAX_TIMESTAMP_GAP_SECS > 0.0);
    }

    let extreme = WetHosieryCouplingParams {
        max_fabric_mass_gain: f32::MAX,
        base_jiggle_damping: f32::NAN,
        max_wet_damping_add: f32::INFINITY,
        ..WetHosieryCouplingParams::default()
    };
    let wetness = CharacterWetnessState::default();
    let state = compute_wet_hosiery_response(&wetness, f32::MAX, f32::INFINITY, &extreme);
    assert!(state.effective_mass_kg.is_finite() && state.effective_mass_kg >= 0.0);
    assert!(state.jiggle_damping.is_finite() && state.jiggle_damping >= 0.0);
    assert!(state.skindent_depth_m.is_finite() && state.skindent_depth_m >= 0.0);
    assert!(state.garter_tension_n.is_finite() && state.garter_tension_n >= 0.0);

    let m = compute_wet_effective_mass_kg(1.0, 1.0, 0.45);
    let m_dry = compute_wet_effective_mass_kg(1.0, 0.0, 0.45);
    assert!(m.is_finite() && m >= m_dry);
    assert!(compute_wet_jiggle_damping(f32::NAN, 0.5, 0.4).is_finite());
    assert!(compute_garter_tension_n(10.0, f32::INFINITY, 0.5, 18.0).is_finite());
    assert!(compute_skindentation_depth_m(f32::NAN, 0.5, 10.0, 18.0, 0.0045).is_finite());
}
