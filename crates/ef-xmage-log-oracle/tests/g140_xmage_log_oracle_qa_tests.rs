#![forbid(unsafe_code)]

//! Integration QA verifying replay log parsing bounds, malformed-input
//! fail-closed handling, exact action accounting conservation, and
//! deterministic cross-format oracle parity/coverage checks.

use ef_xmage_log_oracle::fixtures::{
    CARD_FORGE_1V1_LOG, CARD_FORGE_4P_COMMANDER_LOG, COCKATRICE_1V1_LOG, MTGO_MORT_1V1_LOG,
    MTGO_MORT_DIVERGENT_LOG, XMAGE_1V1_BOLT_COMBAT_TEST, XMAGE_4P_COMMANDER_TEST,
};
use ef_xmage_log_oracle::{
    DEFAULT_ACTIONS_PER_TURN_CAP, DEFAULT_LOG_TURN_CAP, DivergenceKind, LogActionAccounting,
    LogActionOutcome, LogBoundsError, MAX_ACTIONS_PER_TURN_CAP, MAX_LOG_TURN_CAP, OracleTrace,
    XmageOracleError, clamp_actions_per_turn_cap_pure, clamp_turn_cap_pure, compare_traces,
    parse_card_forge_log, parse_cockatrice_log, parse_game_log, parse_mtgo_mort_log,
    parse_xmage_java_test, run_commander_tax_and_replacement_suite,
    run_smart_autopass_parity_suite, run_xmage_log_oracle_showcase_result,
    validate_action_conservation_pure, validate_monotonic_turn_pure,
    validate_turn_action_count_pure, validate_turn_sequence,
};

#[test]
fn replay_log_turn_and_action_bounds_enforce_monotonicity_and_exact_conservation() {
    assert_eq!(clamp_turn_cap_pure(0), 1);
    assert_eq!(
        clamp_turn_cap_pure(DEFAULT_LOG_TURN_CAP),
        DEFAULT_LOG_TURN_CAP
    );
    assert_eq!(clamp_turn_cap_pure(u32::MAX), MAX_LOG_TURN_CAP);

    assert_eq!(clamp_actions_per_turn_cap_pure(0), 1);
    assert_eq!(
        clamp_actions_per_turn_cap_pure(DEFAULT_ACTIONS_PER_TURN_CAP),
        DEFAULT_ACTIONS_PER_TURN_CAP
    );
    assert_eq!(
        clamp_actions_per_turn_cap_pure(u32::MAX),
        MAX_ACTIONS_PER_TURN_CAP
    );

    assert_eq!(validate_turn_sequence(&[1, 1, 2, 5, 10], 100), Ok(5));
    assert_eq!(
        validate_monotonic_turn_pure(5, 4, 100),
        Err(LogBoundsError::TurnOrderRegression {
            prev_turn: 5,
            next_turn: 4,
        })
    );
    assert_eq!(
        validate_monotonic_turn_pure(5, 101, 100),
        Err(LogBoundsError::TurnCapExceeded {
            turn: 101,
            cap: 100,
        })
    );
    assert_eq!(
        validate_turn_action_count_pure(65, 64),
        Err(LogBoundsError::TurnActionCapExceeded {
            actions: 65,
            cap: 64,
        })
    );

    // Fold mixed parsed/ignored/error outcomes and verify exact conservation.
    let outcomes = [
        LogActionOutcome::Parsed,
        LogActionOutcome::Ignored,
        LogActionOutcome::Parsed,
        LogActionOutcome::Error,
        LogActionOutcome::Parsed,
    ];
    let mut acct = LogActionAccounting::default();
    for outcome in outcomes {
        acct = acct.record_pure(outcome).expect("record outcome");
        assert!(acct.is_conserved());
        assert_eq!(acct.validate_conservation_pure(), Ok(acct.total));
    }
    assert_eq!(
        (acct.parsed, acct.ignored, acct.error, acct.total),
        (3, 1, 1, 5)
    );

    // Overflow & mismatch fail closed.
    assert!(matches!(
        validate_action_conservation_pure(u32::MAX, 1, 0, u32::MAX),
        Err(LogBoundsError::ActionConservationMismatch { .. })
    ));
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

#[test]
fn malformed_and_empty_inputs_fail_closed_across_all_log_parsers() {
    let empty_cases = ["", "   ", "\n\t\r\n"];
    for input in empty_cases {
        assert!(matches!(
            parse_xmage_java_test(input),
            Err(XmageOracleError::EmptyInput { .. })
        ));
        assert!(matches!(
            parse_card_forge_log("f", "Forge", input),
            Err(XmageOracleError::EmptyInput { .. })
        ));
        assert!(matches!(
            parse_mtgo_mort_log("m", "MTGO", input),
            Err(XmageOracleError::EmptyInput { .. })
        ));
        assert!(matches!(
            parse_cockatrice_log("c", "Cockatrice", input),
            Err(XmageOracleError::EmptyInput { .. })
        ));
    }

    assert!(matches!(
        parse_game_log("bogus-format", "id", "label", CARD_FORGE_1V1_LOG),
        Err(XmageOracleError::UnsupportedFormat { .. })
    ));
    assert!(matches!(
        parse_xmage_java_test("addCard(Zone.HAND, playerA, \"Unterminated);"),
        Err(XmageOracleError::SyntaxError { .. })
    ));
    assert!(matches!(
        parse_xmage_java_test("/* unclosed comment\nassertLife(playerA, 20);"),
        Err(XmageOracleError::SyntaxError { .. })
    ));
    assert!(matches!(
        parse_xmage_java_test("addCard(Zone.UNKNOWN_ZONE, playerA, \"Sol Ring\");"),
        Err(XmageOracleError::UnknownZone { .. })
    ));
    assert!(matches!(
        parse_xmage_java_test("setStopAt(1, PhaseStep.NO_SUCH_STEP);"),
        Err(XmageOracleError::UnknownPhase { .. })
    ));
    assert!(matches!(
        parse_xmage_java_test("assertLife(playerQ, 20);"),
        Err(XmageOracleError::UnknownPlayer { .. })
    ));
    assert!(matches!(
        parse_xmage_java_test("assertLife(playerA, not_a_number);"),
        Err(XmageOracleError::InvalidInteger { .. })
    ));
    assert!(matches!(
        parse_card_forge_log("f", "Forge", "nonsense chatter without events"),
        Err(XmageOracleError::NoEventsParsed { .. })
    ));
    assert!(matches!(
        parse_mtgo_mort_log("m", "MTGO", "nonsense chatter without events"),
        Err(XmageOracleError::NoEventsParsed { .. })
    ));
    assert!(matches!(
        parse_cockatrice_log("c", "Cockatrice", "nonsense chatter without events"),
        Err(XmageOracleError::NoEventsParsed { .. })
    ));
}

#[test]
fn deterministic_oracle_digests_parity_and_coverage_suites_pass() {
    // Repeat-parse canonical digest determinism across XMage & text logs.
    let x1_a = parse_xmage_java_test(XMAGE_1V1_BOLT_COMBAT_TEST).expect("xmage 1v1 a");
    let x1_b = parse_xmage_java_test(XMAGE_1V1_BOLT_COMBAT_TEST).expect("xmage 1v1 b");
    assert_eq!(
        x1_a.canonical_digest().unwrap(),
        x1_b.canonical_digest().unwrap()
    );

    let x4_a = parse_xmage_java_test(XMAGE_4P_COMMANDER_TEST).expect("xmage 4p a");
    let x4_b = parse_xmage_java_test(XMAGE_4P_COMMANDER_TEST).expect("xmage 4p b");
    assert_eq!(
        x4_a.canonical_digest().unwrap(),
        x4_b.canonical_digest().unwrap()
    );

    let forge_1v1 = parse_card_forge_log("f1", "Forge 1v1", CARD_FORGE_1V1_LOG).expect("forge 1v1");
    let forge_4p =
        parse_card_forge_log("f4", "Forge 4p", CARD_FORGE_4P_COMMANDER_LOG).expect("forge 4p");
    assert_eq!(forge_4p.players.len(), 4);

    let mtgo = parse_mtgo_mort_log("m1", "MTGO 1v1", MTGO_MORT_1V1_LOG).expect("mtgo 1v1");
    let cockatrice =
        parse_cockatrice_log("c1", "Cockatrice 1v1", COCKATRICE_1V1_LOG).expect("cockatrice 1v1");
    let divergent =
        parse_mtgo_mort_log("div", "MTGO Div", MTGO_MORT_DIVERGENT_LOG).expect("mtgo div");

    assert!(compare_traces(&forge_1v1, &mtgo).parity_passed);
    assert!(compare_traces(&mtgo, &cockatrice).parity_passed);
    let div_report = compare_traces(&forge_1v1, &divergent);
    assert!(!div_report.parity_passed);
    assert_eq!(
        div_report.first_divergence.expect("first divergence").kind,
        DivergenceKind::LifeTotal
    );

    // Deterministic showcase, commander tax parity, autopass parity, and oracle coverage.
    let report_a = run_xmage_log_oracle_showcase_result().expect("showcase a");
    let report_b = run_xmage_log_oracle_showcase_result().expect("showcase b");
    assert_eq!(report_a.report_digest, report_b.report_digest);
    assert!(report_a.cross_log_parity_passed);
    assert!(report_a.divergence_detection_verified);

    let tax = run_commander_tax_and_replacement_suite();
    assert!(tax.all_passed);
    let autopass = run_smart_autopass_parity_suite();
    assert!(autopass.all_passed);

    let coverage = OracleTrace::compile_oracle_coverage(
        "Flying\nWhenever this creature enters the battlefield, draw a card.\nDeal 3 damage to any target.",
    );
    assert!(coverage.total_clauses >= 3);
    assert!(coverage.coverage_pct.is_finite() && coverage.coverage_pct > 0.0);
}
