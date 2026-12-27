//! Integration tests for monotonic turn-number validation, bounded per-turn
//! action caps, and exact action conservation in `ef-xmage-log-oracle`.

use ef_xmage_log_oracle::{
    DEFAULT_ACTIONS_PER_TURN_CAP, DEFAULT_LOG_TURN_CAP, LogActionAccounting, LogActionOutcome,
    LogBoundsError, MAX_ACTIONS_PER_TURN_CAP, MAX_LOG_TURN_CAP,
    XMAGE_LOG_BOUNDS_KANI_HARNESS_COUNT, clamp_actions_per_turn_cap_pure, clamp_turn_cap_pure,
    validate_action_conservation_pure, validate_monotonic_turn_pure,
    validate_turn_action_count_pure, validate_turn_sequence,
};

#[test]
fn turn_order_and_action_caps_enforce_bounds() {
    assert_eq!(XMAGE_LOG_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_turn_cap_pure(0), 1);
    assert_eq!(
        clamp_turn_cap_pure(DEFAULT_LOG_TURN_CAP),
        DEFAULT_LOG_TURN_CAP
    );
    assert_eq!(clamp_turn_cap_pure(u32::MAX), MAX_LOG_TURN_CAP);

    assert_eq!(validate_monotonic_turn_pure(1, 1, 10), Ok(1));
    assert_eq!(validate_monotonic_turn_pure(1, 2, 10), Ok(2));
    assert_eq!(
        validate_monotonic_turn_pure(3, 2, 10),
        Err(LogBoundsError::TurnOrderRegression {
            prev_turn: 3,
            next_turn: 2,
        })
    );
    assert_eq!(
        validate_monotonic_turn_pure(10, 11, 10),
        Err(LogBoundsError::TurnCapExceeded { turn: 11, cap: 10 })
    );
    assert_eq!(validate_turn_sequence(&[1, 1, 2, 5], 10), Ok(4));
    assert_eq!(
        validate_turn_sequence(&[1, 4, 3], 10),
        Err(LogBoundsError::TurnOrderRegression {
            prev_turn: 4,
            next_turn: 3,
        })
    );

    assert_eq!(clamp_actions_per_turn_cap_pure(0), 1);
    assert_eq!(
        clamp_actions_per_turn_cap_pure(DEFAULT_ACTIONS_PER_TURN_CAP),
        DEFAULT_ACTIONS_PER_TURN_CAP
    );
    assert_eq!(
        clamp_actions_per_turn_cap_pure(u32::MAX),
        MAX_ACTIONS_PER_TURN_CAP
    );
    assert_eq!(validate_turn_action_count_pure(64, 64), Ok(64));
    assert_eq!(
        validate_turn_action_count_pure(65, 64),
        Err(LogBoundsError::TurnActionCapExceeded {
            actions: 65,
            cap: 64,
        })
    );
}

#[test]
fn log_action_accounting_conserves_exact_totals() {
    let mut acct = LogActionAccounting::default();
    assert!(acct.is_conserved());
    acct = acct
        .record_pure(LogActionOutcome::Parsed)
        .expect("parsed fits");
    acct = acct
        .record_pure(LogActionOutcome::Parsed)
        .expect("parsed fits");
    acct = acct
        .record_pure(LogActionOutcome::Ignored)
        .expect("ignored fits");
    acct = acct
        .record_pure(LogActionOutcome::Error)
        .expect("error fits");

    assert!(acct.is_conserved());
    assert_eq!(acct.parsed, 2);
    assert_eq!(acct.ignored, 1);
    assert_eq!(acct.error, 1);
    assert_eq!(acct.total, 4);
    assert_eq!(acct.validate_conservation_pure(), Ok(4));

    assert_eq!(
        validate_action_conservation_pure(u32::MAX, 1, 0, 0),
        Err(LogBoundsError::ActionConservationMismatch {
            parsed: u32::MAX,
            ignored: 1,
            error: 0,
            total: 0,
        })
    );

    let full = LogActionAccounting {
        parsed: u32::MAX,
        ignored: 0,
        error: 0,
        total: u32::MAX,
    };
    assert_eq!(
        full.record_pure(LogActionOutcome::Parsed),
        Err(LogBoundsError::CounterOverflow)
    );
}
