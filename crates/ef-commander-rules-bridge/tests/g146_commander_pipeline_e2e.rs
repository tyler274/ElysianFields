//! G146.50 E2E QA suite for `ef-commander-rules-bridge`:
//! - Seat-count bounds, priority pass progression, and action index checks
//! - Deterministic rules-bridge showcase

#![forbid(unsafe_code)]

use ef_commander_rules_bridge::{
    MAX_POD_SEATS, MIN_POD_SEATS, PriorityPassOutcome, RulesPriorityBoundsError,
    next_priority_seat_pure, showcase_rules_bridge, step_priority_pass_pure,
    validate_legal_action_index_pure,
};

#[test]
fn priority_bounds_and_showcase_determinism_hold() {
    assert!(next_priority_seat_pure(0, MIN_POD_SEATS - 1).is_err());
    assert!(next_priority_seat_pure(0, MAX_POD_SEATS + 1).is_err());
    assert_eq!(next_priority_seat_pure(3, 4), Ok(0));
    assert_eq!(
        step_priority_pass_pure(0, 3, 4, 3, true),
        Ok(PriorityPassOutcome::ResolveStackTop {
            next_active_seat: 0
        })
    );
    assert_eq!(
        validate_legal_action_index_pure(0, 0),
        Err(RulesPriorityBoundsError::NoLegalActions)
    );

    let a = showcase_rules_bridge();
    let b = showcase_rules_bridge();
    assert_eq!(a, b);
    assert!(a.all_ok);
}
