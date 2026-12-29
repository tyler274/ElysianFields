//! Regression QA suite for `ef-arena-gui-e2e` covering step-cap clamping,
//! monotonic step progression, assertion conservation/overflow guards, wire
//! adapter round-trips, and showcase determinism.

#![forbid(unsafe_code)]

use ef_arena_gui_e2e::{
    E2eAssertionAccounting, E2eAssertionOutcome, E2eBoundsError, MAX_E2E_STEPS, MIN_E2E_STEPS,
    advance_e2e_step_pure, clamp_e2e_step_cap_pure, deck_wire_id, parse_deck_id,
    player_to_wire_seat, run_arena_gui_e2e_showcase, wire_seat_to_player,
};
use ef_commander_live_session::decks::DeckId;
use ef_mtg_rules::PlayerId;

#[test]
fn e2e_step_cap_progression_and_assertion_overflow_guards() {
    assert_eq!(clamp_e2e_step_cap_pure(0), MIN_E2E_STEPS);
    assert_eq!(clamp_e2e_step_cap_pure(u32::MAX), MAX_E2E_STEPS);

    assert_eq!(advance_e2e_step_pure(None, 0, 0), Ok(0));
    assert_eq!(
        advance_e2e_step_pure(None, 1, 0),
        Err(E2eBoundsError::StepCapExhausted { step: 1, cap: 1 })
    );
    assert_eq!(
        advance_e2e_step_pure(Some(3), 3, 10),
        Err(E2eBoundsError::NonMonotonicStep { prev: 3, next: 3 })
    );
    assert_eq!(
        advance_e2e_step_pure(Some(5), 4, 10),
        Err(E2eBoundsError::NonMonotonicStep { prev: 5, next: 4 })
    );
    assert_eq!(advance_e2e_step_pure(Some(5), 6, 10), Ok(6));

    let acct = E2eAssertionAccounting::default()
        .record_checked(E2eAssertionOutcome::Passed)
        .expect("passed")
        .record_checked(E2eAssertionOutcome::Failed)
        .expect("failed")
        .record_checked(E2eAssertionOutcome::Skipped)
        .expect("skipped");
    assert_eq!(acct.validate_conservation_pure(), Ok(3));

    let unconserved = E2eAssertionAccounting {
        passed: 2,
        failed: 0,
        skipped: 0,
        total: 1,
    };
    assert!(matches!(
        unconserved.record_checked(E2eAssertionOutcome::Passed),
        Err(E2eBoundsError::AssertionConservationMismatch { .. })
    ));

    let full = E2eAssertionAccounting {
        passed: u64::MAX,
        failed: 0,
        skipped: 0,
        total: u64::MAX,
    };
    assert_eq!(
        full.record_checked(E2eAssertionOutcome::Passed),
        Err(E2eBoundsError::CounterOverflow)
    );
}

#[test]
fn e2e_adapter_mapping_and_showcase_determinism() {
    for seat in 0..4u8 {
        let pid = wire_seat_to_player(seat);
        assert_eq!(player_to_wire_seat(pid), seat);
    }
    for deck in [
        DeckId::AstralExpress,
        DeckId::BelobogCitadel,
        DeckId::XianzhouLuofu,
        DeckId::PenaconyReverie,
    ] {
        let wire_id = deck_wire_id(deck);
        assert_eq!(parse_deck_id(wire_id), deck);
    }
    assert_eq!(player_to_wire_seat(PlayerId(999)), u8::MAX);
    assert_eq!(parse_deck_id("not-a-valid-deck-id"), DeckId::AstralExpress);

    let report_a = run_arena_gui_e2e_showcase();
    let report_b = run_arena_gui_e2e_showcase();
    assert_eq!(report_a, report_b);
}
