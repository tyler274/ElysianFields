#![forbid(unsafe_code)]
//! Security, accessibility, overflow, underflow, and bounds audit tests for
//! `ef-turn-phase-cinema-ux`.

use ef_turn_phase_cinema_ux::{
    CardFlightTween, FlightAndPopoutTrack, FlightKind, MAX_EXTRA_TURN_QUEUE, MtgTurnStep12,
    ScreenPoint, SkipPhaseFlags, TurnFsmState, advance_turn_step_pure,
};

#[test]
fn reduced_motion_clears_both_flights_and_popouts_immediately() {
    let mut track = FlightAndPopoutTrack::new(false);
    let _flight_id = track.spawn_flight("card-1", "Stelle", 0, FlightKind::HandToStack);
    let _popout_id = track
        .spawn_trigger_popout("card-2", "Herta", 1, "Time to twirl!", 0, 1_200)
        .expect("spawn popout");

    assert_eq!(track.flights.len(), 1);
    assert_eq!(track.popouts.len(), 1);

    track.set_reduced_motion(true);
    assert!(track.flights.is_empty());
    assert!(track.popouts.is_empty());
    assert_eq!(track.completed_flights_count, 1);
    assert_eq!(track.completed_popouts_count, 1);
}

#[test]
fn card_flight_sample_saturates_at_i32_min_y_without_underflow() {
    let tween = CardFlightTween::new(
        1,
        "card-1".to_owned(),
        "Edge Case".to_owned(),
        0,
        FlightKind::CommandZoneToStack,
        (
            ScreenPoint::new(0, i32::MIN),
            ScreenPoint::new(10_000, i32::MIN),
        ),
        500,
    );

    let (pos, _scale, _eased) = tween.sample_at_bps(5_000);
    assert_eq!(pos.y_bps, i32::MIN);
}

#[test]
fn advance_turn_step_handles_tampered_extra_turn_len_and_active_seat() {
    let tampered_stack = TurnFsmState {
        turn_number: 1,
        active_seat: 0,
        seat_count: 4,
        step: MtgTurnStep12::Cleanup,
        extra_turn_stack: [2; MAX_EXTRA_TURN_QUEUE],
        extra_turn_len: MAX_EXTRA_TURN_QUEUE + 17,
        transitions_executed: 0,
    };
    let (next_stack, spec_stack) =
        advance_turn_step_pure(tampered_stack, SkipPhaseFlags::NONE, 400, false);
    assert!(spec_stack.wrapped_to_new_turn);
    assert!(spec_stack.took_extra_turn);
    assert_eq!(next_stack.extra_turn_len, MAX_EXTRA_TURN_QUEUE - 1);
    assert_eq!(next_stack.active_seat, 2);

    let tampered_seat = TurnFsmState {
        turn_number: 1,
        active_seat: u8::MAX,
        seat_count: 4,
        step: MtgTurnStep12::Cleanup,
        extra_turn_stack: [0; MAX_EXTRA_TURN_QUEUE],
        extra_turn_len: 0,
        transitions_executed: 0,
    };
    let (next_seat, spec_seat) =
        advance_turn_step_pure(tampered_seat, SkipPhaseFlags::NONE, 400, false);
    assert!(spec_seat.wrapped_to_new_turn);
    assert!(!spec_seat.took_extra_turn);
    assert!(next_seat.active_seat < next_seat.seat_count);
    assert_eq!(next_seat.active_seat, 0);
}
