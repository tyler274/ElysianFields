//! G146 E2E coverage for `elysian-bevy-probe`: tick clock bounds, frame delta
//! clamping, and overflow-safe runtime accounting.

#![forbid(unsafe_code)]

use elysian_bevy_probe::{
    MAX_FRAME_DELTA_US, MAX_PROBE_TICKS, MIN_FRAME_DELTA_US, ProbeTickClockState,
};

#[test]
fn bevy_probe_clock_enforces_tick_and_delta_bounds() {
    let clock = ProbeTickClockState::new(MAX_PROBE_TICKS.saturating_add(5), u64::MAX);
    assert_eq!(clock.tick_cap, MAX_PROBE_TICKS);

    let min_step = clock.step_tick_pure(0).expect("zero delta clamped to min");
    assert_eq!(min_step.elapsed_us, u64::from(MIN_FRAME_DELTA_US));

    let max_step = clock
        .step_tick_pure(u32::MAX)
        .expect("huge delta clamped to max");
    assert_eq!(max_step.elapsed_us, u64::from(MAX_FRAME_DELTA_US));

    let capped = ProbeTickClockState::new(1, u64::MAX)
        .step_tick_pure(16_667)
        .expect("first tick ok");
    assert!(capped.step_tick_pure(16_667).is_err());
}
