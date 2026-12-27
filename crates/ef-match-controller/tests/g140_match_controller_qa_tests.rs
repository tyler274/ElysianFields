//! Integration QA tests for `ef-match-controller` covering priority pass ring
//! wraparound, turn clock clamping and timeout auto-pass, illegal-action guards,
//! Arena parity matrix validation, and deterministic ring/FNV-1a digests.

#![forbid(unsafe_code)]

use ef_match_controller::{
    ClockTickOutcome, MAX_MATCH_SEATS, MAX_STEP_EXTENSION_SECS, MAX_TIMEOUT_STRIKES,
    MAX_TURN_CLOCK_SECS, MIN_MATCH_SEATS, MIN_TURN_CLOCK_SECS, PriorityActionOutcome,
    PriorityClockError, PriorityClockRing, TurnStepKind, clamp_turn_clock_secs,
    count_alive_seats_pure, evaluate_arena_parity_matrix, fnv1a_64, next_active_seat_in_ring,
    parse_step_key, priority_pass_advance_pure, tick_seat_clock_pure,
};

#[test]
fn four_seat_pass_ring_wraparound_and_step_key_roundtrip() {
    const {
        assert!(MIN_MATCH_SEATS == 2);
        assert!(MAX_MATCH_SEATS == 8);
        assert!(MAX_TIMEOUT_STRIKES == 3);
    }

    for step in TurnStepKind::ALL {
        assert!(parse_step_key(step.step_key()).is_some());
    }
    assert!(parse_step_key("invalid_step").is_none());

    let mut ring = PriorityClockRing::new(4, 180).expect("valid 4-seat ring");
    assert_eq!(ring.alive_count(), 4);
    for (idx, next_seat) in [(0, 1), (1, 2), (2, 3)] {
        assert_eq!(
            ring.pass_priority(idx),
            Ok(PriorityActionOutcome::PassedToSeat {
                next_seat,
                consecutive_passes: (idx + 1) as u8,
            })
        );
    }
    assert_eq!(
        ring.pass_priority(3),
        Ok(PriorityActionOutcome::AdvancedStep {
            new_step: TurnStepKind::Upkeep,
            active_seat: 0,
            new_turn: false,
            turn_number: 1,
        })
    );

    ring.eliminate_seat(2).expect("eliminate seat 2");
    assert_eq!(ring.alive_count(), 3);
    assert_eq!(count_alive_seats_pure(4, ring.eliminated_mask()), 3);
    assert_eq!(
        next_active_seat_in_ring(1, 4, ring.eliminated_mask()),
        Some(3)
    );
    assert_eq!(
        ring.pass_priority(2),
        Err(PriorityClockError::SeatEliminated { seat: 2 })
    );

    assert_eq!(priority_pass_advance_pure(0, 0, 0), (false, false, 0));
    assert_eq!(priority_pass_advance_pure(4, 2, 1), (false, false, 3));
    assert_eq!(priority_pass_advance_pure(4, 3, 2), (true, false, 0));
    assert_eq!(priority_pass_advance_pure(4, 3, 0), (false, true, 0));
}

#[test]
fn turn_clock_clamping_timeout_auto_pass_and_illegal_action_guards() {
    assert_eq!(clamp_turn_clock_secs(0), MIN_TURN_CLOCK_SECS);
    assert_eq!(
        clamp_turn_clock_secs(MIN_TURN_CLOCK_SECS - 1),
        MIN_TURN_CLOCK_SECS
    );
    assert_eq!(
        clamp_turn_clock_secs(MAX_TURN_CLOCK_SECS + 1),
        MAX_TURN_CLOCK_SECS
    );
    assert_eq!(clamp_turn_clock_secs(u32::MAX), MAX_TURN_CLOCK_SECS);

    let (rem, elap, timed_out) = tick_seat_clock_pure(20, 5, 8);
    assert_eq!((rem, elap, timed_out), (12, 13, false));
    let (rem2, elap2, timed_out2) = tick_seat_clock_pure(rem, elap, 100);
    assert_eq!((rem2, elap2, timed_out2), (0, 25, true));

    let mut ring = PriorityClockRing::new(3, MIN_TURN_CLOCK_SECS).expect("valid 3-seat ring");
    assert_eq!(
        ring.pass_priority(9),
        Err(PriorityClockError::SeatOutOfBounds {
            seat: 9,
            seat_count: 3,
        })
    );
    assert_eq!(
        ring.pass_priority(1),
        Err(PriorityClockError::NotPriorityHolder {
            expected: 0,
            actual: 1,
        })
    );
    assert_eq!(
        ring.grant_step_extension(0, MAX_STEP_EXTENSION_SECS + 1),
        Err(PriorityClockError::ExtensionTooLarge {
            secs: MAX_STEP_EXTENSION_SECS + 1,
            max: MAX_STEP_EXTENSION_SECS,
        })
    );

    assert_eq!(ring.grant_step_extension(0, 10), Ok(25));
    assert_eq!(
        ring.tick_priority_clock(0, 10),
        Ok(ClockTickOutcome::Ticked {
            remaining_secs: 15,
            elapsed_secs: 10,
        })
    );
    assert!(ring.seat_clock(0).expect("clock 0").is_time_conserved());

    assert_eq!(
        ring.tick_priority_clock(0, 99),
        Ok(ClockTickOutcome::TimedOutAutoPass {
            seat: 0,
            strikes: 1,
            forfeited: false,
        })
    );
    assert_eq!(ring.priority_holder(), 1);
    assert_eq!(
        ring.tick_priority_clock(0, 1),
        Err(PriorityClockError::ClockExhausted { seat: 0 })
    );
}

#[test]
fn deterministic_ring_digest_and_fnv1a_parity_matrix() {
    assert_eq!(fnv1a_64(b"match-qa"), fnv1a_64(b"match-qa"));
    assert_ne!(fnv1a_64(b"match-qa"), fnv1a_64(b"match-qb"));

    let run = || {
        let mut r = PriorityClockRing::new(4, 120).expect("ring");
        let _ = r.push_stack_item().expect("push");
        let _ = r.pass_priority(0).expect("p0");
        let _ = r.grant_step_extension(1, 15).expect("ext");
        let _ = r.tick_priority_clock(1, 20).expect("tick");
        let _ = r.pass_priority(1).expect("p1");
        r
    };
    let a = run();
    let b = run();
    assert_eq!(a, b);
    assert_eq!(a.digest_u64(), b.digest_u64());
    let json = serde_json::to_string(&a).expect("serialize ring");
    assert!(json.is_ascii());
    let decoded: PriorityClockRing = serde_json::from_str(&json).expect("deserialize ring");
    assert_eq!(decoded.digest_u64(), a.digest_u64());

    let matrix = evaluate_arena_parity_matrix();
    assert_eq!(matrix.axes.len(), 6);
    assert!(matrix.passed);
}
