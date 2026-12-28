#![forbid(unsafe_code)]

use ef_match_controller::{
    ClockTickOutcome, MAX_TIMEOUT_STRIKES, PriorityClockError, PriorityClockRing,
    evaluate_arena_parity_matrix, parse_step_key,
};

#[test]
fn priority_clock_ring_timeout_strikes_forfeit_and_conserve_time() {
    assert!(matches!(
        PriorityClockRing::new(1, 60),
        Err(PriorityClockError::InvalidSeatCount { count: 1 })
    ));
    assert!(matches!(
        PriorityClockRing::new(4, 1),
        Err(PriorityClockError::InvalidClockBank { secs: 1 })
    ));

    let mut ring = PriorityClockRing::new(2, 30).expect("valid 2-seat ring");
    assert_eq!(
        ring.grant_step_extension(0, 121),
        Err(PriorityClockError::ExtensionTooLarge {
            secs: 121,
            max: 120
        })
    );
    let _ = ring.grant_step_extension(0, 15).expect("valid extension");
    assert!(ring.seat_clock(0).expect("clock 0").is_time_conserved());

    let out = ring
        .tick_priority_clock(0, 50)
        .expect("timeout tick succeeds");
    assert!(matches!(
        out,
        ClockTickOutcome::TimedOutAutoPass {
            seat: 0,
            strikes: 1,
            forfeited: false,
        }
    ));
    let clock = ring.seat_clock(0).expect("clock 0");
    assert!(clock.timed_out);
    assert!(clock.is_time_conserved());
    assert_eq!(ring.priority_holder(), 1);
    assert_eq!(
        ring.tick_priority_clock(0, 1),
        Err(PriorityClockError::ClockExhausted { seat: 0 })
    );
    const {
        assert!(MAX_TIMEOUT_STRIKES >= 3);
    }
    assert!(parse_step_key("M1").is_some());
    assert!(parse_step_key("unknown_step").is_none());
}

#[test]
fn arena_parity_matrix_passes_deterministically() {
    let a = evaluate_arena_parity_matrix();
    let b = evaluate_arena_parity_matrix();
    assert!(a.passed, "expected parity matrix pass, got {a:?}");
    assert_eq!(a.axes.len(), 6);
    assert_eq!(a.overall_score_pct, b.overall_score_pct);
}
