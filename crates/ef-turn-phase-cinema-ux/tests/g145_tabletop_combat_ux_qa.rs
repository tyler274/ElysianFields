#![forbid(unsafe_code)]

use ef_turn_phase_cinema_ux::{
    BannerKind, BannerQueue, CinemaUxError, FlightAndPopoutTrack, FlightKind,
    MAX_STANDARD_TRANSITION_MS, MtgTurnStep12, SkipPhaseFlags, advance_turn_step_pure,
    effective_transition_duration_ms_pure, new_turn_fsm_state,
};

#[test]
fn reduced_motion_enforces_zero_ms_skip_across_fsm_banners_and_flights() {
    assert_eq!(effective_transition_duration_ms_pure(500, true), 0);
    assert_eq!(effective_transition_duration_ms_pure(u32::MAX, true), 0);
    assert_eq!(
        effective_transition_duration_ms_pure(u32::MAX, false),
        MAX_STANDARD_TRANSITION_MS
    );

    let fsm = new_turn_fsm_state(4, 0).expect("valid fsm");
    let (next, spec) = advance_turn_step_pure(fsm, SkipPhaseFlags::NONE, 600, true);
    assert_eq!(next.step, MtgTurnStep12::Upkeep);
    assert_eq!(spec.animation_duration_ms, 0);

    let mut banners = BannerQueue::new(true);
    let _ = banners.enqueue(BannerKind::CombatPhase);
    assert!(banners.active_banner().is_none());
    assert_eq!(banners.history.len(), 1);
    assert!(banners.history[0].instant_skipped);

    let mut flights = FlightAndPopoutTrack::new(true);
    let _ = flights.spawn_flight("c1", "Sol Ring", 0, FlightKind::HandToStack);
    assert!(flights.flights.is_empty());
    assert_eq!(flights.completed_flights_count, 1);
}

#[test]
fn zero_duration_flight_and_popout_rejected_outside_reduced_motion() {
    let mut track = FlightAndPopoutTrack::new(false);
    let (a, b) = ef_turn_phase_cinema_ux::default_zone_endpoints(FlightKind::HandToStack);
    assert_eq!(
        track.spawn_flight_with_points("c1", "Bolt", 0, FlightKind::HandToStack, (a, b), 0),
        Err(CinemaUxError::ZeroFlightDuration)
    );
    assert_eq!(
        track.spawn_trigger_popout("c1", "Sol Ring", 0, "Mana trigger", 0, 0),
        Err(CinemaUxError::ZeroPopoutDuration)
    );
}
