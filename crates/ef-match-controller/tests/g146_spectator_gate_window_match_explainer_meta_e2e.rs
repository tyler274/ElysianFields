#![forbid(unsafe_code)]

use ef_match_controller::{
    ClockTickOutcome, PriorityClockError, PriorityClockRing, evaluate_arena_parity_matrix,
    parse_step_key,
};

#[test]
fn priority_clock_ring_guards_invalid_configs_and_extreme_ticks() {
    assert!(matches!(
        PriorityClockRing::new(0, 60),
        Err(PriorityClockError::InvalidSeatCount { count: 0 })
    ));
    assert!(matches!(
        PriorityClockRing::new(4, u32::MAX),
        Err(PriorityClockError::InvalidClockBank { secs: u32::MAX })
    ));

    let mut ring = PriorityClockRing::new(4, 30).expect("valid 4-seat ring");
    assert_eq!(ring.priority_holder(), 0);
    let out = ring
        .tick_priority_clock(0, u32::MAX)
        .expect("saturates cleanly");
    assert!(matches!(
        out,
        ClockTickOutcome::TimedOutAutoPass { seat: 0, .. }
    ));
    assert!(ring.seat_clock(0).expect("seat 0").is_time_conserved());
    assert_eq!(ring.priority_holder(), 1);
    assert!(parse_step_key("M1").is_some());
    assert!(parse_step_key("M\u{202e}1").is_none());
}

#[test]
fn arena_parity_matrix_is_deterministic() {
    let a = evaluate_arena_parity_matrix();
    let b = evaluate_arena_parity_matrix();
    assert!(a.passed);
    assert_eq!(a.overall_score_pct, b.overall_score_pct);
    assert_eq!(a.axes, b.axes);
}
