use ef_match_controller::{
    ClockTickOutcome, MAX_STACK_DEPTH_BOUND, MAX_STEP_EXTENSION_SECS, MAX_TIMEOUT_STRIKES,
    MAX_TURN_CLOCK_SECS, MIN_TURN_CLOCK_SECS, PriorityActionOutcome, PriorityClockError,
    PriorityClockRing, TurnStepKind, clamp_turn_clock_secs, count_alive_seats_pure,
    next_active_seat_in_ring,
};

#[test]
fn priority_ring_rotation_stack_resolution_and_turn_wrap() {
    assert_eq!(
        PriorityClockRing::new(1, 600),
        Err(PriorityClockError::InvalidSeatCount { count: 1 })
    );
    assert_eq!(
        PriorityClockRing::new(9, 600),
        Err(PriorityClockError::InvalidSeatCount { count: 9 })
    );
    assert_eq!(
        PriorityClockRing::new(2, MIN_TURN_CLOCK_SECS - 1),
        Err(PriorityClockError::InvalidClockBank {
            secs: MIN_TURN_CLOCK_SECS - 1
        })
    );
    assert_eq!(
        PriorityClockRing::new(2, MAX_TURN_CLOCK_SECS + 1),
        Err(PriorityClockError::InvalidClockBank {
            secs: MAX_TURN_CLOCK_SECS + 1
        })
    );

    let mut ring = PriorityClockRing::new(3, 300).expect("valid 3-seat ring");
    assert_eq!(ring.step(), TurnStepKind::Untap);
    assert_eq!(ring.turn_number(), 1);

    // Reject out-of-turn priority pass fail-closed.
    assert_eq!(
        ring.pass_priority(1),
        Err(PriorityClockError::NotPriorityHolder {
            expected: 0,
            actual: 1
        })
    );

    // Stack push resets consecutive passes and resolves after all surviving seats pass.
    assert_eq!(
        ring.pass_priority(0),
        Ok(PriorityActionOutcome::PassedToSeat {
            next_seat: 1,
            consecutive_passes: 1
        })
    );
    assert_eq!(ring.push_stack_item(), Ok(1));
    assert_eq!(ring.consecutive_passes(), 0);
    // Still seat 1's priority? Pushing leaves priority holder unchanged and zeroes passes.
    assert_eq!(
        ring.pass_priority(1),
        Ok(PriorityActionOutcome::PassedToSeat {
            next_seat: 2,
            consecutive_passes: 1
        })
    );
    assert_eq!(
        ring.pass_priority(2),
        Ok(PriorityActionOutcome::PassedToSeat {
            next_seat: 0,
            consecutive_passes: 2
        })
    );
    assert_eq!(
        ring.pass_priority(0),
        Ok(PriorityActionOutcome::ResolvedTopOfStack {
            new_stack_depth: 0,
            active_seat: 0
        })
    );

    // Eliminate seat 1; ring skips straight from seat 0 to seat 2.
    ring.eliminate_seat(1).expect("eliminate seat 1");
    assert_eq!(ring.alive_count(), 2);
    assert_eq!(count_alive_seats_pure(3, ring.eliminated_mask()), 2);
    assert_eq!(
        next_active_seat_in_ring(0, 3, ring.eliminated_mask()),
        Some(2)
    );
    assert_eq!(
        ring.pass_priority(1),
        Err(PriorityClockError::SeatEliminated { seat: 1 })
    );

    // Advance all 12 steps to wrap from cleanup to turn 2, active seat 2.
    for expected_idx in 1..TurnStepKind::ALL.len() {
        let holder = ring.priority_holder();
        assert_eq!(
            ring.pass_priority(holder),
            Ok(PriorityActionOutcome::PassedToSeat {
                next_seat: 2,
                consecutive_passes: 1
            })
        );
        let outcome = ring.pass_priority(2).expect("step advance");
        assert_eq!(
            outcome,
            PriorityActionOutcome::AdvancedStep {
                new_step: TurnStepKind::ALL[expected_idx],
                active_seat: 0,
                new_turn: false,
                turn_number: 1
            }
        );
    }

    assert_eq!(ring.step(), TurnStepKind::Cleanup);
    assert_eq!(
        ring.pass_priority(0),
        Ok(PriorityActionOutcome::PassedToSeat {
            next_seat: 2,
            consecutive_passes: 1
        })
    );
    assert_eq!(
        ring.pass_priority(2),
        Ok(PriorityActionOutcome::AdvancedStep {
            new_step: TurnStepKind::Untap,
            active_seat: 2,
            new_turn: true,
            turn_number: 2
        })
    );
    assert_eq!(ring.step().step_key(), "ut");
}

#[test]
fn turn_clock_conservation_extensions_and_fail_closed_timeouts() {
    assert_eq!(clamp_turn_clock_secs(0), MIN_TURN_CLOCK_SECS);
    assert_eq!(clamp_turn_clock_secs(99_999), MAX_TURN_CLOCK_SECS);

    let mut ring = PriorityClockRing::new(2, 60).expect("valid 2-seat ring");
    let d0 = ring.digest_u64();

    // Grant bounded extension and verify conservation invariant.
    assert_eq!(
        ring.grant_step_extension(0, MAX_STEP_EXTENSION_SECS + 1),
        Err(PriorityClockError::ExtensionTooLarge {
            secs: MAX_STEP_EXTENSION_SECS + 1,
            max: MAX_STEP_EXTENSION_SECS
        })
    );
    assert_eq!(ring.grant_step_extension(0, 30), Ok(90));
    let c0 = ring.seat_clock(0).expect("seat 0 clock");
    assert!(c0.is_time_conserved());
    assert_eq!(c0.remaining_secs, 90);
    assert_eq!(c0.elapsed_secs, 0);

    // Partial tick conserves total time and changes deterministic digest.
    assert_eq!(
        ring.tick_priority_clock(0, 25),
        Ok(ClockTickOutcome::Ticked {
            remaining_secs: 65,
            elapsed_secs: 25
        })
    );
    assert!(ring.seat_clock(0).expect("seat 0").is_time_conserved());
    assert_ne!(ring.digest_u64(), d0);

    // Overshoot tick clamps remaining to 0, records timeout strike, auto-passes priority.
    assert_eq!(
        ring.tick_priority_clock(0, 500),
        Ok(ClockTickOutcome::TimedOutAutoPass {
            seat: 0,
            strikes: 1,
            forfeited: false
        })
    );
    assert_eq!(ring.priority_holder(), 1);
    let c0_after = ring.seat_clock(0).expect("seat 0 after timeout");
    assert!(c0_after.is_time_conserved());
    assert_eq!(c0_after.remaining_secs, 0);
    assert_eq!(c0_after.elapsed_secs, 90);

    // Further ticks or extensions on exhausted clock fail closed.
    assert_eq!(
        ring.tick_priority_clock(0, 1),
        Err(PriorityClockError::ClockExhausted { seat: 0 })
    );
    assert_eq!(
        ring.grant_step_extension(0, 10),
        Err(PriorityClockError::ClockExhausted { seat: 0 })
    );

    // Stack overflow bound check.
    for _ in 0..MAX_STACK_DEPTH_BOUND {
        ring.push_stack_item().expect("within stack bound");
    }
    assert_eq!(
        ring.push_stack_item(),
        Err(PriorityClockError::StackDepthOverflow {
            depth: MAX_STACK_DEPTH_BOUND + 1,
            max: MAX_STACK_DEPTH_BOUND
        })
    );
    assert_eq!(MAX_TIMEOUT_STRIKES, 3);
}
