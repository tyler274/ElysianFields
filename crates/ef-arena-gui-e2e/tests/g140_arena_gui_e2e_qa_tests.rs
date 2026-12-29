#![forbid(unsafe_code)]

use ef_arena_gui_e2e::{
    ArenaGuiE2eShowcaseReport, DEFAULT_E2E_STEP_CAP, E2E_BOUNDS_KANI_HARNESS_COUNT,
    E2eAssertionAccounting, E2eAssertionOutcome, E2eBoundsError, MAX_E2E_STEPS, MIN_E2E_STEPS,
    SHOWCASE_SEED, advance_e2e_step_pure, clamp_e2e_step_cap_pure, deck_wire_id, parse_deck_id,
    player_to_wire_seat, run_arena_gui_e2e_showcase, run_arena_gui_e2e_showcase_json,
    wire_seat_to_player,
};
use ef_arena_gui_state::ArenaScreen;
use ef_commander_live_session::DeckId;
use ef_mtg_rules::PlayerId;

#[test]
fn e2e_step_cap_monotonic_progression_and_assertion_conservation_hold() {
    assert_eq!(E2E_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_e2e_step_cap_pure(0), MIN_E2E_STEPS);
    assert_eq!(
        clamp_e2e_step_cap_pure(DEFAULT_E2E_STEP_CAP),
        DEFAULT_E2E_STEP_CAP
    );
    assert_eq!(clamp_e2e_step_cap_pure(u32::MAX), MAX_E2E_STEPS);

    // Strictly monotonic progression up to step cap, then fail-closed exhaustion.
    let cap = 8_u32;
    let mut prev = None;
    for step in 0..cap {
        let next = advance_e2e_step_pure(prev, step, cap).expect("monotonic step");
        assert_eq!(next, step);
        prev = Some(next);
    }
    assert_eq!(
        advance_e2e_step_pure(prev, cap, cap),
        Err(E2eBoundsError::StepCapExhausted { step: cap, cap })
    );
    assert_eq!(
        advance_e2e_step_pure(Some(4), 4, cap),
        Err(E2eBoundsError::NonMonotonicStep { prev: 4, next: 4 })
    );
    assert_eq!(
        advance_e2e_step_pure(Some(4), 2, cap),
        Err(E2eBoundsError::NonMonotonicStep { prev: 4, next: 2 })
    );

    // Conservation invariant across all assertion outcomes.
    let mut acct = E2eAssertionAccounting::default();
    for outcome in [
        E2eAssertionOutcome::Passed,
        E2eAssertionOutcome::Passed,
        E2eAssertionOutcome::Failed,
        E2eAssertionOutcome::Skipped,
    ] {
        acct = acct.record_checked(outcome).expect("record outcome");
        assert!(acct.is_conserved());
    }
    assert_eq!(acct.passed, 2);
    assert_eq!(acct.failed, 1);
    assert_eq!(acct.skipped, 1);
    assert_eq!(acct.total, 4);
    assert_eq!(acct.validate_conservation_pure(), Ok(4));

    let corrupt = E2eAssertionAccounting {
        passed: 3,
        failed: 1,
        skipped: 0,
        total: 3,
    };
    assert_eq!(
        corrupt.validate_conservation_pure(),
        Err(E2eBoundsError::AssertionConservationMismatch { sum: 4, total: 3 })
    );
}

#[test]
fn wire_seat_and_deck_id_adapters_roundtrip_strictly() {
    for seat in 0_u8..4 {
        let player = wire_seat_to_player(seat);
        assert_eq!(player_to_wire_seat(player), seat);
    }
    assert_eq!(player_to_wire_seat(PlayerId(1)), 0);
    assert_eq!(player_to_wire_seat(PlayerId(4)), 3);

    for deck in DeckId::ALL {
        let wire = deck_wire_id(deck);
        assert!(!wire.is_empty());
        assert!(wire.is_ascii());
        assert_eq!(parse_deck_id(wire), deck);
    }
    assert_eq!(parse_deck_id("unknown_deck_id_g140"), DeckId::AstralExpress);
}

#[test]
fn showcase_loopback_scenario_trace_digest_is_deterministic_and_verified() {
    let report_a = run_arena_gui_e2e_showcase();
    let report_b = run_arena_gui_e2e_showcase();

    assert_eq!(report_a.seed, SHOWCASE_SEED);
    assert_eq!(report_a.human_seats, 4);
    assert!(report_a.snapshots_audited > 0);
    assert!(report_a.max_snapshot_bytes > 0);
    assert!(report_a.redaction_verified);
    assert!(report_a.reconnect_verified);
    assert!(report_a.adversarial_frames_rejected);
    assert!(report_a.rejected_frames >= 2);
    assert_eq!(report_a.final_screen, ArenaScreen::MatchSummary);
    assert_eq!(report_a.winner_seat, Some(0));

    // Trace digest must match identically across repeated deterministic runs.
    assert_eq!(report_a.outcome_digest, report_b.outcome_digest);
    assert_ne!(report_a.outcome_digest, 0);

    // JSON helper round-trips back to an equivalent showcase report.
    let json = run_arena_gui_e2e_showcase_json();
    let decoded: ArenaGuiE2eShowcaseReport =
        serde_json::from_str(&json).expect("decode showcase json");
    assert_eq!(decoded.outcome_digest, report_a.outcome_digest);
    assert_eq!(decoded.seed, SHOWCASE_SEED);
    assert!(decoded.redaction_verified && decoded.reconnect_verified);
}
