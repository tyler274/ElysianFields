//! Regression tests for the `ef-raccoon-betrayal-director` hardening audit.

#![forbid(unsafe_code)]

use ef_mtg_rules::PlayerId;
use ef_raccoon_betrayal_director::{RaccoonBetrayalDirector, VoteOutcome};

#[test]
fn emergency_vote_containment_failure_leaves_gold_balances_untouched() {
    let mut dir =
        RaccoonBetrayalDirector::new_1v3("audit-atomic", 7, "Doomsday Engine", 100, 50, 200, 45)
            .expect("create director");
    let _ = dir.start_raid().expect("start raid");

    let traitor = dir.authoritative_traitor();
    let loyalists = dir.living_loyalists();
    let caller = loyalists[0];
    let other1 = loyalists[1];
    let other2 = loyalists[2];

    let initial_pool = dir.initial_gold_pool();
    assert_eq!(dir.total_gold_in_circulation(), initial_pool);

    // Reveal the traitor first via valid emergency vote.
    let res = dir
        .call_emergency_vote(
            caller,
            traitor,
            &[
                (caller, true),
                (other1, true),
                (other2, true),
                (traitor, false),
            ],
        )
        .expect("valid reveal vote");
    assert_eq!(res.outcome, VoteOutcome::TraitorRevealedAndPenalized);
    assert_eq!(dir.total_gold_in_circulation(), initial_pool);
    assert!(dir.is_revealed());

    // Eliminate caller so a subsequent containment vote called by dead caller fails attack_seat.
    let _ = dir.resolve_combat_attack_seat(traitor, caller, 500);
    assert!(!dir.is_seat_alive(caller));

    let traitor_gold_before = dir
        .redact_for_seat(traitor)
        .seats
        .get(&traitor)
        .expect("traitor seat")
        .personal_gold;
    let caller_gold_before = dir
        .redact_for_seat(caller)
        .seats
        .get(&caller)
        .expect("caller seat")
        .personal_gold;

    // Attempting containment vote by eliminated caller must fail WITHOUT seizing traitor gold.
    let err = dir.call_emergency_vote(
        caller,
        traitor,
        &[(other1, true), (other2, true), (traitor, false)],
    );
    assert!(err.is_err());

    let traitor_gold_after = dir
        .redact_for_seat(traitor)
        .seats
        .get(&traitor)
        .expect("traitor seat")
        .personal_gold;
    let caller_gold_after = dir
        .redact_for_seat(caller)
        .seats
        .get(&caller)
        .expect("caller seat")
        .personal_gold;
    assert_eq!(traitor_gold_before, traitor_gold_after);
    assert_eq!(caller_gold_before, caller_gold_after);
    assert_eq!(dir.total_gold_in_circulation(), initial_pool);
}

#[test]
fn unrevealed_views_pass_zero_leak_audit_and_reject_duplicate_ballots() {
    let mut dir =
        RaccoonBetrayalDirector::new_1v3("audit-leak", 13, "Star Beast", 100, 50, 200, 45)
            .expect("create director");
    let _ = dir.start_raid().expect("start raid");

    let traitor = dir.authoritative_traitor();
    let _ = dir
        .perform_covert_skim(traitor, 10)
        .expect("covert skim succeeds");
    assert!(dir.verify_all_views_redacted().is_empty());

    let caller = dir.living_loyalists()[0];
    let dup = dir.call_emergency_vote(
        caller,
        PlayerId(traitor.0),
        &[(caller, true), (caller, true)],
    );
    assert!(dup.is_err());
    assert!(dir.verify_all_views_redacted().is_empty());
}
