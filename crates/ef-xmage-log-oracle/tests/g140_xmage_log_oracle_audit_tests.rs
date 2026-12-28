#![forbid(unsafe_code)]
//! Regression tests for the ef-xmage-log-oracle security, bounds, and determinism audit.

use ef_mtg_rules::FormatRules;
use ef_xmage_log_oracle::{
    MAX_ORACLE_INPUT_BYTES, MAX_PLACE_CARD_COPIES, OracleTrace, TraceEvent, TraceSourceKind,
    TraceZone, XmageOracleError, parse_card_forge_log, parse_cockatrice_log, parse_mtgo_mort_log,
    parse_xmage_java_test,
};

#[test]
fn xmage_parser_rejects_reversed_parens_without_panicking() {
    let malformed = "public class Reversed extends CardTestPlayerBase {\n  foo)(;\n}\n";
    let err = parse_xmage_java_test(malformed).expect_err("reversed parens must fail");
    assert!(matches!(err, XmageOracleError::SyntaxError { .. }));
}

#[test]
fn parsers_reject_oversized_inputs_before_processing() {
    let oversized = "a".repeat(MAX_ORACLE_INPUT_BYTES + 1);
    assert!(matches!(
        parse_xmage_java_test(&oversized),
        Err(XmageOracleError::SyntaxError { .. })
    ));
    assert!(matches!(
        parse_card_forge_log("f", "Forge", &oversized),
        Err(XmageOracleError::SyntaxError { .. })
    ));
    assert!(matches!(
        parse_mtgo_mort_log("m", "MTGO", &oversized),
        Err(XmageOracleError::SyntaxError { .. })
    ));
    assert!(matches!(
        parse_cockatrice_log("c", "Cockatrice", &oversized),
        Err(XmageOracleError::SyntaxError { .. })
    ));
}

#[test]
fn place_card_copy_cap_blocks_oom_in_dsl_and_trace_conversion() {
    let too_many = MAX_PLACE_CARD_COPIES + 1;
    let src = format!(
        "public class Spam extends CardTestPlayerBase {{\n  addCard(Zone.LIBRARY, playerA, \"Island\", {too_many});\n}}\n"
    );
    assert!(matches!(
        parse_xmage_java_test(&src),
        Err(XmageOracleError::InvalidArgument { .. })
    ));

    let mut trace = OracleTrace::new(
        "spam",
        "Spam",
        TraceSourceKind::XmageSinglePlayer,
        FormatRules::Standard,
        vec!["playerA".to_owned()],
    );
    trace.events.push(TraceEvent::PlaceCard {
        zone: TraceZone::Library,
        player: "playerA".to_owned(),
        card_name: "Island".to_owned(),
        count: too_many,
    });
    assert!(matches!(
        trace.to_scenario_builder(),
        Err(XmageOracleError::ScenarioConversion { .. })
    ));
}

#[test]
fn log_life_loss_saturates_on_i32_min_and_counters_saturate_on_u32_max() {
    let forge_log = format!("Turn: 1 (PlayerA)\nPlayerA loses {} life.\n", i32::MIN);
    let forge = parse_card_forge_log("f_min", "Forge Min", &forge_log).expect("parse forge");
    match &forge.events[1] {
        TraceEvent::LifeChange { delta, .. } => assert_eq!(*delta, i32::MAX),
        other => panic!("unexpected event: {other:?}"),
    }

    let mtgo_log = format!("[Turn 1 - PlayerA]\nPlayerA loses {} life.\n", i32::MIN);
    let mtgo = parse_mtgo_mort_log("m_min", "MTGO Min", &mtgo_log).expect("parse mtgo");
    match &mtgo.events[1] {
        TraceEvent::LifeChange { delta, .. } => assert_eq!(*delta, i32::MAX),
        other => panic!("unexpected event: {other:?}"),
    }

    let mut trace = OracleTrace::new(
        "cnt",
        "Counter Sat",
        TraceSourceKind::NativeEngine,
        FormatRules::Standard,
        vec!["playerA".to_owned()],
    );
    for _ in 0..3 {
        trace.events.push(TraceEvent::CounterChange {
            player: "playerA".to_owned(),
            card_name: "Bear".to_owned(),
            counter_kind: "+1/+1".to_owned(),
            delta: i32::MAX,
        });
    }
    let snap = trace.simulate_snapshot();
    let val = snap
        .counters
        .get(&("playerA".to_owned(), "Bear".to_owned(), "+1/+1".to_owned()))
        .copied()
        .expect("counter entry");
    assert_eq!(val, u32::MAX);
}
