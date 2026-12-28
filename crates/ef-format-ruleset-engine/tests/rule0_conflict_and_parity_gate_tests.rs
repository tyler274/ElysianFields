//! Integration tests for Rule-0 conflict rejection, starter floor, and 4-seat parity.

use ef_format_ruleset_engine::{
    DecklistVisibility, FormatId, RULE0_PARITY_KANI_HARNESS_COUNT, Rule0ParityError,
    SeatRulesetParityView, StarterFloorDecision, canonicalize_rule0_overrides,
    compute_canonical_ruleset_parity_hash, evaluate_starter_floor_pure,
    verify_four_seat_ruleset_parity,
};

#[test]
fn rule0_overrides_reject_conflicts_and_hash_is_order_independent() {
    let err = canonicalize_rule0_overrides(&["Sol Ring", " Mana Crypt "], &["mana crypt"])
        .expect_err("card in both allowed and banned must fail closed");
    assert_eq!(
        err,
        Rule0ParityError::ConflictingOverrides {
            cards: vec!["mana crypt".to_owned()],
        }
    );

    let a = canonicalize_rule0_overrides(
        &["Sol Ring", "Rhystic Study", "sol ring"],
        &["Primeval Titan"],
    )
    .expect("clean overrides A");
    let b = canonicalize_rule0_overrides(
        &["rhystic study", "SOL RING"],
        &["primeval titan", "Primeval Titan"],
    )
    .expect("clean overrides B");
    assert_eq!(a, b);

    let ha = compute_canonical_ruleset_parity_hash(
        FormatId::Commander,
        DecklistVisibility::Closed,
        false,
        &a,
    );
    let hb = compute_canonical_ruleset_parity_hash(
        FormatId::Commander,
        DecklistVisibility::Closed,
        false,
        &b,
    );
    assert_eq!(ha, hb);

    let hc = compute_canonical_ruleset_parity_hash(
        FormatId::Commander,
        DecklistVisibility::Open,
        false,
        &a,
    );
    assert_ne!(ha, hc);
    assert_eq!(RULE0_PARITY_KANI_HARNESS_COUNT, 2);
}

#[test]
fn starter_floor_and_four_seat_parity_gate_fail_closed() {
    assert_eq!(
        evaluate_starter_floor_pure(true, false, false),
        StarterFloorDecision::LegalStarterFloor
    );
    assert!(evaluate_starter_floor_pure(true, false, true).is_legal());
    assert_eq!(
        evaluate_starter_floor_pure(true, true, true),
        StarterFloorDecision::RejectedAdminOverride
    );
    assert_eq!(
        evaluate_starter_floor_pure(false, false, false),
        StarterFloorDecision::RejectedBaseFormat
    );

    let overrides = canonicalize_rule0_overrides(&[], &[]).expect("empty overrides");
    let h = compute_canonical_ruleset_parity_hash(
        FormatId::Commander,
        DecklistVisibility::Closed,
        false,
        &overrides,
    );
    let pod = [0u8, 1, 2, 3].map(|seat_index| SeatRulesetParityView {
        seat_index,
        format: FormatId::Commander,
        visibility: DecklistVisibility::Closed,
        ruleset_hash: h,
    });
    assert_eq!(verify_four_seat_ruleset_parity(&pod), Ok(h));

    let mut dup_pod = pod;
    dup_pod[3].seat_index = 0;
    assert_eq!(
        verify_four_seat_ruleset_parity(&dup_pod),
        Err(Rule0ParityError::DuplicateSeat { seat_index: 0 })
    );

    let mut vis_pod = pod;
    vis_pod[2].visibility = DecklistVisibility::Open;
    assert_eq!(
        verify_four_seat_ruleset_parity(&vis_pod),
        Err(Rule0ParityError::VisibilityMismatch {
            seat_index: 2,
            expected: DecklistVisibility::Closed,
            actual: DecklistVisibility::Open,
        })
    );

    let mut hash_pod = pod;
    hash_pod[1].ruleset_hash = h ^ 1;
    assert_eq!(
        verify_four_seat_ruleset_parity(&hash_pod),
        Err(Rule0ParityError::HashMismatch {
            seat_index: 1,
            expected: h,
            actual: h ^ 1,
        })
    );
}
