#![forbid(unsafe_code)]

use ef_match_controller::{
    MAX_TURN_CLOCK_SECS, MIN_TURN_CLOCK_SECS, PriorityClockError, PriorityClockRing,
    SeatClockState, TurnStepKind, clamp_turn_clock_secs, count_alive_seats_pure,
    next_active_seat_in_ring, priority_pass_advance_pure, tick_seat_clock_pure,
};

#[test]
fn g143_turn_step_cycle_wraps_and_clock_conserves_time() {
    assert_eq!(clamp_turn_clock_secs(0), MIN_TURN_CLOCK_SECS);
    assert_eq!(clamp_turn_clock_secs(u32::MAX), MAX_TURN_CLOCK_SECS);

    // Verify full 12-step MTG cycle wraps cleanly once at Cleanup -> Untap.
    let mut step = TurnStepKind::Untap;
    let mut wrapped_count = 0u32;
    for idx in 0..12u8 {
        assert_eq!(step.index(), idx);
        let (next, wrapped) = step.next();
        if wrapped {
            wrapped_count += 1;
            assert_eq!(step, TurnStepKind::Cleanup);
            assert_eq!(next, TurnStepKind::Untap);
        }
        step = next;
    }
    assert_eq!(wrapped_count, 1);

    let clock = SeatClockState::new(120);
    assert!(clock.is_time_conserved());
    let (rem, elap, expired) = tick_seat_clock_pure(120, 0, 45);
    assert_eq!((rem, elap, expired), (75, 45, false));
    assert_eq!(rem + elap, 120);
    let (rem2, elap2, expired2) = tick_seat_clock_pure(rem, elap, 500);
    assert_eq!((rem2, elap2, expired2), (0, 120, true));
}

#[test]
fn g143_priority_ring_rotation_elimination_and_pass_mutex() {
    assert_eq!(next_active_seat_in_ring(0, 1, 0), None);
    assert_eq!(next_active_seat_in_ring(0, 9, 0), None);
    assert_eq!(next_active_seat_in_ring(0, 4, 0b1111), None);
    assert_eq!(next_active_seat_in_ring(1, 4, 0b0100), Some(3));
    assert_eq!(count_alive_seats_pure(4, 0b0101), 2);
    assert_eq!(count_alive_seats_pure(9, 0), 0);

    // Mutual exclusion: never resolve stack and advance step simultaneously.
    for alive in 0..=4u8 {
        for passes in 0..=4u8 {
            for depth in [0u16, 1, 5] {
                let (resolve, advance, next_p) = priority_pass_advance_pure(alive, passes, depth);
                assert!(!(resolve && advance));
                if alive > 0 {
                    assert!(next_p < alive);
                }
            }
        }
    }

    assert!(matches!(
        PriorityClockRing::new(1, 120),
        Err(PriorityClockError::InvalidSeatCount { count: 1 })
    ));
    assert!(matches!(
        PriorityClockRing::new(4, 1),
        Err(PriorityClockError::InvalidClockBank { secs: 1 })
    ));
}
