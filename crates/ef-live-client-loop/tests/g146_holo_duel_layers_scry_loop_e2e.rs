//! G146.62 E2E QA suite for `ef-live-client-loop`:
//! - Spiral-of-death timestep clamping and sequence overflow guard
//! - Bounded ring queue overflow safety

#![forbid(unsafe_code)]

use ef_live_client_loop::{
    ClientLoopBoundsError, InputQueueRingState, MAX_ACCUMULATOR_TICKS, MAX_STEPS_PER_FRAME,
    step_fixed_timestep_pure,
};

#[test]
fn live_client_loop_clamps_spiral_dt_and_queue_overflow() {
    let step = step_fixed_timestep_pure(0, u64::MAX, 16, 0).expect("clamped");
    assert_eq!(step.clamped_total_ticks, MAX_ACCUMULATOR_TICKS);
    assert!(step.steps_executed <= MAX_STEPS_PER_FRAME);
    assert_eq!(
        u64::from(step.steps_executed) * 16 + step.accumulator_ticks,
        step.clamped_total_ticks
    );
    assert!(matches!(
        step_fixed_timestep_pure(0, 16, 16, u64::MAX),
        Err(ClientLoopBoundsError::TickSequenceExhausted { .. })
    ));

    let mut ring = InputQueueRingState::new(1).expect("ring");
    assert_eq!(ring.push_back(), Ok(0));
    assert!(matches!(
        ring.push_back(),
        Err(ClientLoopBoundsError::InputQueueFull {
            len: 1,
            capacity: 1
        })
    ));
}
