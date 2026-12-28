#![forbid(unsafe_code)]

use ef_commander_rules_bridge::{
    MAX_POD_SEATS, MIN_POD_SEATS, PriorityPassOutcome, RulesPriorityBoundsError,
    next_priority_seat_pure, showcase_rules_bridge, step_priority_pass_pure,
    validate_legal_action_index_pure,
};

#[test]
fn g144_rules_bridge_priority_bounds_and_showcase_invariants() {
    assert_eq!(
        next_priority_seat_pure(0, MIN_POD_SEATS - 1),
        Err(RulesPriorityBoundsError::InvalidSeatCount {
            count: MIN_POD_SEATS - 1
        })
    );
    assert_eq!(
        next_priority_seat_pure(0, MAX_POD_SEATS + 1),
        Err(RulesPriorityBoundsError::InvalidSeatCount {
            count: MAX_POD_SEATS + 1
        })
    );
    assert_eq!(next_priority_seat_pure(3, 4), Ok(0));

    assert_eq!(
        step_priority_pass_pure(0, 3, 4, 3, true),
        Ok(PriorityPassOutcome::ResolveStackTop {
            next_active_seat: 0
        })
    );
    assert_eq!(
        step_priority_pass_pure(0, 3, 4, 3, false),
        Ok(PriorityPassOutcome::AdvancePhase {
            next_active_seat: 0
        })
    );
    assert_eq!(
        validate_legal_action_index_pure(0, 0),
        Err(RulesPriorityBoundsError::NoLegalActions)
    );
    assert_eq!(
        validate_legal_action_index_pure(5, 3),
        Err(RulesPriorityBoundsError::InvalidActionIndex {
            index: 5,
            action_count: 3
        })
    );

    let s1 = showcase_rules_bridge();
    let s2 = showcase_rules_bridge();
    assert_eq!(s1, s2);
    assert!(s1.all_ok);
}
