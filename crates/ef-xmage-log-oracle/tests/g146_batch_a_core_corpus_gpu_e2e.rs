//! G146.79 E2E tests for `ef-xmage-log-oracle`.
//!
//! Covers oversize/unknown format rejections, strict monotonic turn order and
//! action-count caps, and overflow-safe accounting conservation.

#![forbid(unsafe_code)]

use ef_xmage_log_oracle::{
    LogActionAccounting, LogActionOutcome, LogBoundsError, MAX_ACTIONS_PER_TURN_CAP,
    MAX_LOG_TURN_CAP, MAX_ORACLE_INPUT_BYTES, clamp_actions_per_turn_cap_pure, clamp_turn_cap_pure,
    parse_card_forge_log, parse_game_log, parse_xmage_java_test, validate_monotonic_turn_pure,
    validate_turn_action_count_pure, validate_turn_sequence,
};

#[test]
fn xmage_oracle_bounds_monotonic_turns_and_accounting_hold() {
    let huge = "a".repeat(MAX_ORACLE_INPUT_BYTES + 1);
    assert!(parse_card_forge_log("huge", "huge", &huge).is_err());
    assert!(parse_xmage_java_test(&huge).is_err());
    assert!(parse_game_log("bogus", "id", "name", "Turn: 1 (A)").is_err());

    assert_eq!(clamp_turn_cap_pure(0), 1);
    assert_eq!(clamp_turn_cap_pure(u32::MAX), MAX_LOG_TURN_CAP);
    assert_eq!(clamp_actions_per_turn_cap_pure(0), 1);
    assert_eq!(
        clamp_actions_per_turn_cap_pure(u32::MAX),
        MAX_ACTIONS_PER_TURN_CAP
    );

    assert_eq!(validate_turn_sequence(&[1, 1, 2, 3], 10), Ok(4));
    assert!(matches!(
        validate_monotonic_turn_pure(3, 2, 10),
        Err(LogBoundsError::TurnOrderRegression { .. })
    ));
    assert!(matches!(
        validate_turn_action_count_pure(11, 10),
        Err(LogBoundsError::TurnActionCapExceeded { .. })
    ));

    let acct = LogActionAccounting::default()
        .record_pure(LogActionOutcome::Parsed)
        .expect("parsed")
        .record_pure(LogActionOutcome::Ignored)
        .expect("ignored");
    assert!(acct.is_conserved());
    let maxed = LogActionAccounting {
        parsed: u32::MAX,
        ignored: 0,
        error: 0,
        total: u32::MAX,
    };
    assert_eq!(
        maxed.record_pure(LogActionOutcome::Error),
        Err(LogBoundsError::CounterOverflow)
    );
}
