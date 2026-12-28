use ef_commander_rules_bridge::rules_action_and_priority_bounds::{
    MAX_POD_SEATS, MIN_POD_SEATS, PriorityPassOutcome, RULES_BRIDGE_BOUNDS_KANI_HARNESS_COUNT,
    RulesPriorityBoundsError, next_priority_seat_pure, step_priority_pass_pure,
    validate_legal_action_index_pure,
};

#[test]
fn priority_rotation_and_autopass_advance_cleanly_for_2_to_6_seats() {
    assert_eq!(RULES_BRIDGE_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        next_priority_seat_pure(0, MIN_POD_SEATS - 1),
        Err(RulesPriorityBoundsError::InvalidSeatCount { count: 1 })
    );
    assert_eq!(
        next_priority_seat_pure(0, MAX_POD_SEATS + 1),
        Err(RulesPriorityBoundsError::InvalidSeatCount { count: 7 })
    );
    assert_eq!(
        next_priority_seat_pure(4, 4),
        Err(RulesPriorityBoundsError::InvalidSeatIndex {
            seat: 4,
            seat_count: 4,
        })
    );
    assert_eq!(next_priority_seat_pure(3, 4), Ok(0));

    assert_eq!(
        step_priority_pass_pure(0, 0, 4, 0, false),
        Ok(PriorityPassOutcome::PassToNextSeat {
            next_seat: 1,
            consecutive_passes: 1,
        })
    );
    assert_eq!(
        step_priority_pass_pure(0, 3, 4, 3, false),
        Ok(PriorityPassOutcome::AdvancePhase {
            next_active_seat: 0,
        })
    );
    assert_eq!(
        step_priority_pass_pure(2, 1, 4, 3, true),
        Ok(PriorityPassOutcome::ResolveStackTop {
            next_active_seat: 2,
        })
    );
}

#[test]
fn legal_action_index_validation_fails_closed() {
    assert_eq!(
        validate_legal_action_index_pure(0, 0),
        Err(RulesPriorityBoundsError::NoLegalActions)
    );
    assert_eq!(
        validate_legal_action_index_pure(5, 5),
        Err(RulesPriorityBoundsError::InvalidActionIndex {
            index: 5,
            action_count: 5,
        })
    );
    assert_eq!(validate_legal_action_index_pure(4, 5), Ok(4));
}
