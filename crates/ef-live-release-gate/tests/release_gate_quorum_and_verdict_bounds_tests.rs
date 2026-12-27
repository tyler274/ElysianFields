use ef_live_release_gate::{
    GateOutcome, GateVerdict, RELEASE_GATE_BOUNDS_KANI_HARNESS_COUNT, ReleaseDecision,
    ReleaseGateAccounting, ReleaseGateBoundsError, combine_quorum_with_verdict, downgrade_pure,
    evaluate_quorum_pure,
};

#[test]
fn quorum_fails_closed_and_verdict_only_downgrades() {
    assert_eq!(RELEASE_GATE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        downgrade_pure(GateVerdict::Pass, GateVerdict::Hold),
        GateVerdict::Hold
    );
    assert_eq!(
        downgrade_pure(GateVerdict::Hold, GateVerdict::Pass),
        GateVerdict::Hold
    );
    assert_eq!(
        downgrade_pure(GateVerdict::Reject, GateVerdict::Pass),
        GateVerdict::Reject
    );
    assert_eq!(
        GateVerdict::from_release_decision(&ReleaseDecision::Approved),
        GateVerdict::Pass
    );
    assert_eq!(
        GateVerdict::from_release_decision(&ReleaseDecision::Blocked {
            blockers: Vec::new(),
        }),
        GateVerdict::Reject
    );

    assert_eq!(
        evaluate_quorum_pure(0, 0, 0, 0, 0),
        (false, GateVerdict::Hold)
    );
    assert_eq!(
        evaluate_quorum_pure(3, 3, 0, 0, 0),
        (true, GateVerdict::Pass)
    );
    assert_eq!(
        evaluate_quorum_pure(3, 2, 0, 1, 0),
        (false, GateVerdict::Hold)
    );
    assert_eq!(
        evaluate_quorum_pure(3, 2, 1, 0, 0),
        (false, GateVerdict::Reject)
    );
    assert_eq!(
        evaluate_quorum_pure(3, 3, 0, 0, 1),
        (false, GateVerdict::Reject)
    );
}

#[test]
fn accounting_conserves_counts_and_overflow_fails_closed() {
    let mut acct = ReleaseGateAccounting::default();
    acct = acct
        .step_checked(GateOutcome::Pass, true)
        .expect("mandatory pass");
    acct = acct
        .step_checked(GateOutcome::Pass, true)
        .expect("mandatory pass");
    acct = acct
        .step_checked(GateOutcome::Skip, false)
        .expect("advisory skip");
    assert!(acct.is_conserved(3));
    assert!(acct.is_mandatory_conserved());
    assert_eq!(
        combine_quorum_with_verdict(GateVerdict::Pass, acct, 0),
        GateVerdict::Pass
    );

    acct = acct
        .step_checked(GateOutcome::Skip, true)
        .expect("mandatory skip");
    assert!(acct.is_conserved(4));
    assert!(acct.is_mandatory_conserved());
    assert_eq!(
        combine_quorum_with_verdict(GateVerdict::Pass, acct, 0),
        GateVerdict::Hold
    );

    let maxed = ReleaseGateAccounting {
        pass: u32::MAX,
        ..ReleaseGateAccounting::default()
    };
    assert_eq!(
        maxed.step_checked(GateOutcome::Pass, false),
        Err(ReleaseGateBoundsError::CounterOverflow)
    );
}
