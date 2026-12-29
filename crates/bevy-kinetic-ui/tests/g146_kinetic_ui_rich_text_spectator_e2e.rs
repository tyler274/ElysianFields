#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `bevy-kinetic-ui`:
//! spring damping bounds, stagger overflow safety, and sequence clamping.

use bevy_kinetic_ui::{
    MAX_DAMPING_RATIO_BPS, MAX_SEQUENCE_MS, MAX_STAGGER_MS, checked_stagger_offset_ms_pure,
    clamp_damping_ratio_bps_pure, clamp_stagger_delay_ms_pure, clamped_stagger_offset_ms_pure,
};

#[test]
fn spring_damping_and_stagger_bounds_prevent_overflow() {
    assert_eq!(
        clamp_damping_ratio_bps_pure(u16::MAX),
        MAX_DAMPING_RATIO_BPS
    );
    assert_eq!(clamp_stagger_delay_ms_pure(u32::MAX), MAX_STAGGER_MS);
    assert_eq!(checked_stagger_offset_ms_pure(4, 100), Ok(400));
    assert!(checked_stagger_offset_ms_pure(u32::MAX, 100).is_err());
    assert_eq!(
        clamped_stagger_offset_ms_pure(u32::MAX, u32::MAX),
        MAX_SEQUENCE_MS
    );
}
