//! G146 E2E coverage for `ef-turn-phase-cinema-ux`: reduced-motion 0 ms skip,
//! transition duration clamping, and deterministic showcase parity.

#![forbid(unsafe_code)]

use ef_turn_phase_cinema_ux::{
    MAX_STANDARD_TRANSITION_MS, REDUCED_MOTION_TRANSITION_MS,
    effective_transition_duration_ms_pure, showcase_turn_phase_cinema_ux,
};

#[test]
fn cinema_reduced_motion_and_duration_bounds_hold() {
    assert_eq!(
        effective_transition_duration_ms_pure(u32::MAX, true),
        REDUCED_MOTION_TRANSITION_MS
    );
    assert_eq!(
        effective_transition_duration_ms_pure(u32::MAX, false),
        MAX_STANDARD_TRANSITION_MS
    );

    let a = showcase_turn_phase_cinema_ux();
    let b = showcase_turn_phase_cinema_ux();
    assert_eq!(a, b);
}
