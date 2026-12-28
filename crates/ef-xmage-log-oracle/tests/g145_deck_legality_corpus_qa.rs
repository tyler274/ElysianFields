#![forbid(unsafe_code)]

use ef_xmage_log_oracle::{
    LogBoundsError, MAX_ORACLE_INPUT_BYTES, parse_card_forge_log, parse_xmage_java_test,
    run_commander_oracle_parity_json, validate_monotonic_turn_pure, validate_turn_sequence,
};

#[test]
fn xmage_and_card_forge_parsers_reject_oversized_and_non_monotonic_turns() {
    let oversized = "x".repeat(MAX_ORACLE_INPUT_BYTES + 1);
    assert!(parse_card_forge_log("big", "big", &oversized).is_err());
    assert!(parse_xmage_java_test(&oversized).is_err());

    assert_eq!(
        validate_monotonic_turn_pure(5, 4, 20),
        Err(LogBoundsError::TurnOrderRegression {
            prev_turn: 5,
            next_turn: 4
        })
    );
    assert_eq!(validate_turn_sequence(&[1, 2, 2, 3], 20), Ok(4));
}

#[test]
fn commander_oracle_parity_report_json_is_deterministic_and_pure_ascii() {
    let j1 = run_commander_oracle_parity_json().expect("parity json 1");
    let j2 = run_commander_oracle_parity_json().expect("parity json 2");
    assert_eq!(j1, j2);
    assert!(j1.is_ascii());
    assert!(!j1.is_empty());
}
