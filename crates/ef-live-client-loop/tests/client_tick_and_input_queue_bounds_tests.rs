//! Integration tests for `ef_live_client_loop::client_tick_and_input_queue_bounds`.

use ef_live_client_loop::{
    CLIENT_LOOP_BOUNDS_KANI_HARNESS_COUNT, ClientLoopBoundsError, DEFAULT_FRAME_DELTA_TICKS,
    DEFAULT_INPUT_QUEUE_CAP, FIXED_STEP_TICKS, FixedTimestepState, InputQueueRingState,
    MAX_ACCUMULATOR_TICKS, MAX_FIXED_STEP_TICKS, MAX_INPUT_QUEUE_CAP, MAX_STEPS_PER_FRAME,
    MIN_FIXED_STEP_TICKS, MIN_INPUT_QUEUE_CAP, advance_tick_sequence,
    check_tick_sequence_monotonic, clamp_accumulator_ticks, clamp_fixed_step_ticks,
    clamp_input_queue_cap, step_fixed_timestep_pure,
};

#[test]
fn fixed_timestep_clamps_spiral_of_death_and_conserves_ticks() {
    assert_eq!(CLIENT_LOOP_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(FIXED_STEP_TICKS, DEFAULT_FRAME_DELTA_TICKS);
    assert_eq!(clamp_fixed_step_ticks(0), MIN_FIXED_STEP_TICKS);
    assert_eq!(clamp_fixed_step_ticks(u32::MAX), MAX_FIXED_STEP_TICKS);
    assert_eq!(clamp_accumulator_ticks(u64::MAX), MAX_ACCUMULATOR_TICKS);

    let mut state = FixedTimestepState::default();
    let out = state
        .advance_frame(u64::MAX)
        .expect("spike delta should clamp safely");
    assert_eq!(out.clamped_total_ticks, MAX_ACCUMULATOR_TICKS);
    assert_eq!(out.steps_executed, 15);
    assert_eq!(out.accumulator_ticks, 10);
    assert_eq!(out.tick_sequence, 15);
    assert_eq!(out.dropped_delta_ticks, u64::MAX - MAX_ACCUMULATOR_TICKS);
    assert_eq!(
        u64::from(out.steps_executed) * u64::from(FIXED_STEP_TICKS) + out.accumulator_ticks,
        out.clamped_total_ticks
    );

    // Per-frame step cap kicks in when step size is 1 tick and accumulator is full.
    let capped =
        step_fixed_timestep_pure(MAX_ACCUMULATOR_TICKS, 0, 1, 100).expect("step cap should hold");
    assert_eq!(capped.steps_executed, MAX_STEPS_PER_FRAME);
    assert_eq!(
        capped.accumulator_ticks,
        MAX_ACCUMULATOR_TICKS - u64::from(MAX_STEPS_PER_FRAME)
    );
    assert_eq!(capped.tick_sequence, 100 + u64::from(MAX_STEPS_PER_FRAME));
}

#[test]
fn tick_sequence_is_monotonic_and_overflow_safe() {
    assert_eq!(advance_tick_sequence(10, 5), Ok(15));
    assert_eq!(
        advance_tick_sequence(u64::MAX - 2, 3),
        Err(ClientLoopBoundsError::TickSequenceExhausted {
            current: u64::MAX - 2,
            delta: 3,
        })
    );
    assert_eq!(
        step_fixed_timestep_pure(0, 32, 16, u64::MAX - 1),
        Err(ClientLoopBoundsError::TickSequenceExhausted {
            current: u64::MAX - 1,
            delta: 2,
        })
    );

    assert_eq!(check_tick_sequence_monotonic(10, 10), Ok(10));
    assert_eq!(check_tick_sequence_monotonic(10, 12), Ok(12));
    assert_eq!(
        check_tick_sequence_monotonic(12, 11),
        Err(ClientLoopBoundsError::TickSequenceRegression {
            previous: 12,
            next: 11,
        })
    );
}

#[test]
fn input_queue_ring_enforces_capacity_wrap_and_overwrite_bounds() {
    assert_eq!(clamp_input_queue_cap(0), MIN_INPUT_QUEUE_CAP);
    assert_eq!(clamp_input_queue_cap(usize::MAX), MAX_INPUT_QUEUE_CAP);
    const { assert!(DEFAULT_INPUT_QUEUE_CAP <= MAX_INPUT_QUEUE_CAP) };

    assert_eq!(
        InputQueueRingState::new(0),
        Err(ClientLoopBoundsError::InvalidQueueCapacity { capacity: 0 })
    );
    assert_eq!(
        InputQueueRingState::new(MAX_INPUT_QUEUE_CAP + 1),
        Err(ClientLoopBoundsError::InvalidQueueCapacity {
            capacity: MAX_INPUT_QUEUE_CAP + 1,
        })
    );

    let mut ring = InputQueueRingState::new(3).expect("valid capacity");
    assert_eq!(
        ring.pop_front(),
        Err(ClientLoopBoundsError::InputQueueEmpty)
    );
    assert_eq!(ring.push_back(), Ok(0));
    assert_eq!(ring.push_back(), Ok(1));
    assert_eq!(ring.push_back(), Ok(2));
    assert!(ring.is_full());
    assert_eq!(
        ring.push_back(),
        Err(ClientLoopBoundsError::InputQueueFull {
            len: 3,
            capacity: 3,
        })
    );

    // Pop one and wrap tail back to slot 0.
    assert_eq!(ring.pop_front(), Ok(0));
    assert_eq!(ring.head(), 1);
    assert_eq!(ring.push_back(), Ok(0));
    assert!(ring.is_full());

    // Overwriting oldest advances head and counts dropped events.
    assert_eq!(ring.push_overwrite_oldest(), 1);
    assert_eq!(ring.head(), 2);
    assert_eq!(ring.len(), 3);
    assert_eq!(ring.dropped_events(), 1);
    assert_eq!(ring.pop_front(), Ok(2));
    assert_eq!(ring.pop_front(), Ok(0));
    assert_eq!(ring.pop_front(), Ok(1));
    assert!(ring.is_empty());
}
