//! Integration tests for probe tick-count clamping, frame-delta microsecond
//! clamping, and overflow-safe cumulative runtime checks in `elysian-bevy-probe`.

use elysian_bevy_probe::{
    BEVY_PROBE_BOUNDS_KANI_HARNESS_COUNT, BevyProbeBoundsError, DEFAULT_FRAME_DELTA_US,
    DEFAULT_PROBE_TICK_CAP, MAX_CUMULATIVE_RUNTIME_US, MAX_FRAME_DELTA_US, MAX_PROBE_TICKS,
    MIN_FRAME_DELTA_US, ProbeTickClockState, checked_accumulate_runtime_us_pure,
    clamp_frame_delta_us_pure, clamp_probe_tick_cap_pure, validate_frame_delta_us_pure,
    validate_probe_tick_count_pure,
};

#[test]
fn tick_caps_and_frame_deltas_enforce_bounds() {
    assert_eq!(BEVY_PROBE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_probe_tick_cap_pure(0), 1);
    assert_eq!(
        clamp_probe_tick_cap_pure(DEFAULT_PROBE_TICK_CAP),
        DEFAULT_PROBE_TICK_CAP
    );
    assert_eq!(clamp_probe_tick_cap_pure(u32::MAX), MAX_PROBE_TICKS);

    assert_eq!(
        validate_probe_tick_count_pure(0, DEFAULT_PROBE_TICK_CAP),
        Err(BevyProbeBoundsError::ZeroProbeTicks)
    );
    assert_eq!(validate_probe_tick_count_pure(240, 240), Ok(240));
    assert_eq!(
        validate_probe_tick_count_pure(241, 240),
        Err(BevyProbeBoundsError::ProbeTickCapExceeded {
            ticks: 241,
            cap: 240,
        })
    );

    assert_eq!(clamp_frame_delta_us_pure(0), MIN_FRAME_DELTA_US);
    assert_eq!(
        clamp_frame_delta_us_pure(DEFAULT_FRAME_DELTA_US),
        DEFAULT_FRAME_DELTA_US
    );
    assert_eq!(clamp_frame_delta_us_pure(u32::MAX), MAX_FRAME_DELTA_US);
    assert_eq!(
        validate_frame_delta_us_pure(0),
        Err(BevyProbeBoundsError::FrameDeltaOutOfBounds { delta_us: 0 })
    );
    assert_eq!(
        validate_frame_delta_us_pure(MAX_FRAME_DELTA_US + 1),
        Err(BevyProbeBoundsError::FrameDeltaOutOfBounds {
            delta_us: MAX_FRAME_DELTA_US + 1,
        })
    );
}

#[test]
fn cumulative_runtime_and_clock_are_overflow_safe() {
    assert_eq!(
        checked_accumulate_runtime_us_pure(u64::MAX, 1, u64::MAX),
        Err(BevyProbeBoundsError::RuntimeOverflow)
    );
    assert_eq!(
        checked_accumulate_runtime_us_pure(90, 20, 100),
        Err(BevyProbeBoundsError::RuntimeBudgetExceeded {
            elapsed_us: 110,
            budget_us: 100,
        })
    );
    assert_eq!(checked_accumulate_runtime_us_pure(80, 20, 100), Ok(100));

    let capped = ProbeTickClockState::new(u32::MAX, u64::MAX);
    assert_eq!(capped.tick_cap, MAX_PROBE_TICKS);
    assert_eq!(capped.runtime_budget_us, MAX_CUMULATIVE_RUNTIME_US);

    let mut clock = ProbeTickClockState::new(2, 50_000);
    clock = clock.step_tick_pure(20_000).expect("tick 1 fits");
    assert_eq!(clock.ticks_executed, 1);
    assert_eq!(clock.elapsed_us, 20_000);
    assert_eq!(
        clock.step_tick_pure(40_000),
        Err(BevyProbeBoundsError::RuntimeBudgetExceeded {
            elapsed_us: 60_000,
            budget_us: 50_000,
        })
    );
    clock = clock.step_tick_pure(30_000).expect("tick 2 fits exact");
    assert_eq!(clock.ticks_executed, 2);
    assert_eq!(clock.elapsed_us, 50_000);
    assert_eq!(
        clock.step_tick_pure(1),
        Err(BevyProbeBoundsError::ProbeTickCapExceeded { ticks: 2, cap: 2 })
    );
}
