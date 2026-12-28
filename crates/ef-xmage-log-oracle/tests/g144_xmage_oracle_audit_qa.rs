#![forbid(unsafe_code)]

use ef_xmage_log_oracle::{
    LogActionAccounting, LogActionOutcome, LogBoundsError, MAX_ACTIONS_PER_TURN_CAP,
    MAX_LOG_TURN_CAP, MAX_ORACLE_INPUT_BYTES, clamp_actions_per_turn_cap_pure, clamp_turn_cap_pure,
    parse_card_forge_log, parse_game_log, parse_xmage_java_test, validate_action_conservation_pure,
    validate_monotonic_turn_pure, validate_turn_action_count_pure, validate_turn_sequence,
};

#[test]
fn xmage_and_text_log_parsers_reject_oversized_and_unknown_inputs() {
    let oversized = "x".repeat(MAX_ORACLE_INPUT_BYTES + 1);
    assert!(parse_card_forge_log("big", "big", &oversized).is_err());
    assert!(parse_xmage_java_test(&oversized).is_err());
    assert!(parse_game_log("unknown_fmt", "id", "name", "Turn: 1 (PlayerA)").is_err());
    assert!(parse_card_forge_log("empty", "empty", "   \n  ").is_err());
}

#[test]
fn turn_order_and_action_caps_enforce_monotonic_bounds() {
    assert_eq!(clamp_turn_cap_pure(0), 1);
    assert_eq!(clamp_turn_cap_pure(u32::MAX), MAX_LOG_TURN_CAP);
    assert_eq!(clamp_actions_per_turn_cap_pure(0), 1);
    assert_eq!(
        clamp_actions_per_turn_cap_pure(u32::MAX),
        MAX_ACTIONS_PER_TURN_CAP
    );

    assert_eq!(validate_monotonic_turn_pure(2, 2, 10), Ok(2));
    assert_eq!(
        validate_monotonic_turn_pure(3, 2, 10),
        Err(LogBoundsError::TurnOrderRegression {
            prev_turn: 3,
            next_turn: 2
        })
    );
    assert_eq!(
        validate_monotonic_turn_pure(10, 11, 10),
        Err(LogBoundsError::TurnCapExceeded { turn: 11, cap: 10 })
    );
    assert_eq!(validate_turn_sequence(&[1, 1, 2, 3, 5], 10), Ok(5));
    assert!(validate_turn_sequence(&[1, 3, 2], 10).is_err());

    assert_eq!(validate_turn_action_count_pure(8, 8), Ok(8));
    assert_eq!(
        validate_turn_action_count_pure(9, 8),
        Err(LogBoundsError::TurnActionCapExceeded { actions: 9, cap: 8 })
    );
}

#[test]
fn action_accounting_conserves_totals_and_detects_overflow() {
    let mut acct = LogActionAccounting::default();
    acct = acct.record_pure(LogActionOutcome::Parsed).expect("parsed");
    acct = acct
        .record_pure(LogActionOutcome::Ignored)
        .expect("ignored");
    acct = acct.record_pure(LogActionOutcome::Error).expect("error");
    assert!(acct.is_conserved());
    assert_eq!(acct.validate_conservation_pure(), Ok(3));

    assert!(matches!(
        validate_action_conservation_pure(u32::MAX, 1, 0, u32::MAX),
        Err(LogBoundsError::ActionConservationMismatch { .. })
    ));

    let maxed = LogActionAccounting {
        parsed: u32::MAX,
        ignored: 0,
        error: 0,
        total: u32::MAX,
    };
    assert_eq!(
        maxed.record_pure(LogActionOutcome::Parsed),
        Err(LogBoundsError::CounterOverflow)
    );
}
