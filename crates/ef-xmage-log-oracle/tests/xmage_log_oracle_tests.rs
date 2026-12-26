//! Integration tests for XMage Java DSL transpilation, Forge/MTGO/Cockatrice parsing,
//! differential parity checks, fail-closed errors, and showcase report generation.

use ef_mtg_rules::FormatRules;
use ef_xmage_log_oracle::fixtures::{
    CARD_FORGE_1V1_LOG, CARD_FORGE_4P_COMMANDER_LOG, COCKATRICE_1V1_LOG, MTGO_MORT_1V1_LOG,
    MTGO_MORT_DIVERGENT_LOG, XMAGE_1V1_BOLT_COMBAT_TEST, XMAGE_4P_COMMANDER_TEST,
};
use ef_xmage_log_oracle::{
    DivergenceKind, OracleTrace, TraceAssertion, TraceEvent, TracePhase, TraceSnapshot,
    TraceSourceKind, TraceZone, XmageOracleError, compare_snapshots, compare_traces,
    parse_card_forge_log, parse_cockatrice_log, parse_game_log, parse_mtgo_mort_log,
    parse_xmage_java_test, run_xmage_log_oracle_showcase, run_xmage_log_oracle_showcase_json,
    run_xmage_log_oracle_showcase_result, transpile_xmage_to_scenario, verify_trace_assertions,
};

#[test]
fn parses_xmage_1v1_bolt_combat_test() {
    let trace = parse_xmage_java_test(XMAGE_1V1_BOLT_COMBAT_TEST).expect("valid xmage 1v1 test");
    assert_eq!(trace.source_kind, TraceSourceKind::XmageSinglePlayer);
    assert_eq!(trace.format, FormatRules::Standard);
    assert_eq!(trace.players, vec!["playerA", "playerB"]);
    assert!(trace.events.iter().any(|e| matches!(
        e,
        TraceEvent::CastSpell { card_name, player, .. }
            if card_name == "Lightning Bolt" && player == "playerA"
    )));
    assert!(trace.events.iter().any(|e| matches!(
        e,
        TraceEvent::SetChoice { choice, .. } if choice == "Yes"
    )));
    assert!(trace.events.iter().any(|e| matches!(
        e,
        TraceEvent::AddTarget { target, .. } if target == "playerB"
    )));
    assert!(trace.events.iter().any(|e| matches!(
        e,
        TraceEvent::DeclareAttacker { card_name, .. } if card_name == "Grizzly Bears"
    )));
    assert!(trace.events.iter().any(|e| matches!(
        e,
        TraceEvent::DeclareBlocker { card_name, attacker, .. }
            if card_name == "Wall of Wood" && attacker == "Grizzly Bears"
    )));
    assert!(trace.events.iter().any(|e| matches!(
        e,
        TraceEvent::StopAt {
            turn: 1,
            phase: TracePhase::End,
            ..
        }
    )));
    assert_eq!(trace.assertions.len(), 7);
}

#[test]
fn parses_xmage_4p_commander_test() {
    let trace = parse_xmage_java_test(XMAGE_4P_COMMANDER_TEST).expect("valid xmage 4p test");
    assert_eq!(trace.source_kind, TraceSourceKind::XmageMultiPlayer);
    assert_eq!(trace.format, FormatRules::Commander);
    assert_eq!(
        trace.players,
        vec!["playerA", "playerB", "playerC", "playerD"]
    );
    assert!(trace.events.iter().any(|e| matches!(
        e,
        TraceEvent::PlaceCard { zone: TraceZone::Command, card_name, .. }
            if card_name == "Atraxa, Praetors' Voice"
    )));
    assert!(trace.events.iter().any(|e| matches!(
        e,
        TraceEvent::ActivateAbility { card_name, .. } if card_name == "Sol Ring"
    )));
    assert!(trace.assertions.iter().any(|a| matches!(
        a,
        TraceAssertion::Winner { player } if player == "playerA"
    )));
}

#[test]
fn transpiles_xmage_1v1_to_scenario_dsl_and_executes() {
    let builder =
        transpile_xmage_to_scenario(XMAGE_1V1_BOLT_COMBAT_TEST).expect("transpile 1v1 succeeds");
    assert_eq!(builder.format, FormatRules::Standard);
    assert_eq!(builder.players.len(), 2);
    let outcome = builder.execute().expect("scenario executes cleanly");
    assert!(outcome.assertions_checked >= 1);
}

#[test]
fn transpiles_xmage_4p_to_scenario_dsl_and_executes() {
    let builder =
        transpile_xmage_to_scenario(XMAGE_4P_COMMANDER_TEST).expect("transpile 4p succeeds");
    assert_eq!(builder.format, FormatRules::Commander);
    assert_eq!(builder.players.len(), 4);
    let outcome = builder.execute().expect("4p scenario executes cleanly");
    assert!(outcome.assertions_checked >= 1);
}

#[test]
fn parses_xmage_block_comments_and_escaped_quotes() {
    let snippet = r#"
        public class CommentTest extends CardTestPlayerBase {
            @Test
            public void testQuotes() {
                /* Multi-line
                   comment block */
                addCard(Zone.BATTLEFIELD, playerA, "Jace, \"The Mind Sculptor\"", 1);
                setStopAt(1, PhaseStep.UPKEEP);
                assertPermanentCount(playerA, "Jace, \"The Mind Sculptor\"", 1);
            }
        }
    "#;
    let trace = parse_xmage_java_test(snippet).expect("comments and escaped quotes parse");
    assert!(trace.events.iter().any(|e| matches!(
        e,
        TraceEvent::PlaceCard { card_name, .. } if card_name == "Jace, \"The Mind Sculptor\""
    )));
}

#[test]
fn parses_xmage_counter_count_assertion() {
    let snippet = r#"
        public class CounterTest extends CardTestPlayerBase {
            public void testCounters() {
                addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
                assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 2);
            }
        }
    "#;
    let trace = parse_xmage_java_test(snippet).expect("counter assertion parses");
    assert!(trace.assertions.iter().any(|a| matches!(
        a,
        TraceAssertion::CounterCount { counter_kind, expected: 2, .. } if counter_kind == "P1P1"
    )));
}

#[test]
fn parses_card_forge_1v1_log() {
    let trace =
        parse_card_forge_log("f1", "Forge 1v1", CARD_FORGE_1V1_LOG).expect("forge 1v1 parses");
    assert_eq!(trace.source_kind, TraceSourceKind::CardForge);
    assert_eq!(trace.format, FormatRules::Standard);
    let snap = trace.simulate_snapshot();
    assert_eq!(snap.life.get("PlayerB").copied(), Some(17));
    assert_eq!(snap.winner.as_deref(), Some("PlayerA"));
    assert_eq!(
        snap.counters
            .get(&(
                "PlayerA".to_owned(),
                "Grizzly Bears".to_owned(),
                "+1/+1".to_owned()
            ))
            .copied(),
        Some(1)
    );
}

#[test]
fn parses_card_forge_4p_commander_log() {
    let trace = parse_card_forge_log("f4", "Forge 4p", CARD_FORGE_4P_COMMANDER_LOG)
        .expect("forge 4p parses");
    assert_eq!(trace.format, FormatRules::Commander);
    assert_eq!(trace.players.len(), 4);
    let snap = trace.simulate_snapshot();
    assert_eq!(snap.life.get("PlayerB").copied(), Some(36));
    assert!(snap.eliminated.contains("PlayerD"));
    assert_eq!(snap.winner.as_deref(), Some("PlayerA"));
}

#[test]
fn parses_mtgo_mort_1v1_log() {
    let trace = parse_mtgo_mort_log("m1", "MTGO 1v1", MTGO_MORT_1V1_LOG).expect("mtgo 1v1 parses");
    assert_eq!(trace.source_kind, TraceSourceKind::MtgoMort);
    let snap = trace.simulate_snapshot();
    assert_eq!(snap.life.get("PlayerB").copied(), Some(17));
    assert_eq!(
        snap.zone_counts
            .get(&("PlayerA".to_owned(), TraceZone::Graveyard))
            .copied(),
        Some(1)
    );
    assert_eq!(snap.winner.as_deref(), Some("PlayerA"));
}

#[test]
fn parses_cockatrice_1v1_log() {
    let trace = parse_cockatrice_log("c1", "Cockatrice 1v1", COCKATRICE_1V1_LOG)
        .expect("cockatrice 1v1 parses");
    assert_eq!(trace.source_kind, TraceSourceKind::Cockatrice);
    let snap = trace.simulate_snapshot();
    assert_eq!(snap.life.get("PlayerB").copied(), Some(17));
    assert_eq!(
        snap.zone_counts
            .get(&("PlayerA".to_owned(), TraceZone::Hand))
            .copied(),
        Some(1)
    );
    assert_eq!(snap.winner.as_deref(), Some("PlayerA"));
}

#[test]
fn parse_game_log_dispatcher_supports_all_aliases_and_rejects_unknown() {
    assert!(parse_game_log("forge", "a", "A", CARD_FORGE_1V1_LOG).is_ok());
    assert!(parse_game_log("card-forge", "a", "A", CARD_FORGE_1V1_LOG).is_ok());
    assert!(parse_game_log("mtgo", "a", "A", MTGO_MORT_1V1_LOG).is_ok());
    assert!(parse_game_log("mort", "a", "A", MTGO_MORT_1V1_LOG).is_ok());
    assert!(parse_game_log("cockatrice", "a", "A", COCKATRICE_1V1_LOG).is_ok());
    let err = parse_game_log("unknown_engine", "a", "A", "foo").unwrap_err();
    assert!(matches!(err, XmageOracleError::UnsupportedFormat { .. }));
}

#[test]
fn cross_log_differential_parity_passes_across_all_three_log_formats() {
    let forge = parse_card_forge_log("forge", "Forge", CARD_FORGE_1V1_LOG).expect("forge");
    let mtgo = parse_mtgo_mort_log("mtgo", "MTGO", MTGO_MORT_1V1_LOG).expect("mtgo");
    let cockatrice =
        parse_cockatrice_log("cockatrice", "Cockatrice", COCKATRICE_1V1_LOG).expect("cockatrice");

    let diff_fm = compare_traces(&forge, &mtgo);
    assert!(
        diff_fm.parity_passed,
        "unexpected Forge vs MTGO divergence: {:?}",
        diff_fm.divergences
    );
    assert!(diff_fm.first_divergence.is_none());

    let diff_mc = compare_traces(&mtgo, &cockatrice);
    assert!(
        diff_mc.parity_passed,
        "unexpected MTGO vs Cockatrice divergence: {:?}",
        diff_mc.divergences
    );
}

#[test]
fn differential_comparator_pinpoints_first_divergence_on_life_mismatch() {
    let forge = parse_card_forge_log("forge", "Forge", CARD_FORGE_1V1_LOG).expect("forge");
    let divergent =
        parse_mtgo_mort_log("div", "MTGO Divergent", MTGO_MORT_DIVERGENT_LOG).expect("div");
    let diff = compare_traces(&forge, &divergent);
    assert!(!diff.parity_passed);
    let first = diff.first_divergence.expect("first divergence present");
    assert_eq!(first.kind, DivergenceKind::LifeTotal);
    assert!(first.key.contains("PlayerB"));
    assert!(first.detail.contains("17"));
    assert!(first.detail.contains("16"));
}

#[test]
fn differential_comparator_detects_zone_permanent_counter_and_winner_mismatches() {
    let mut ref_snap = TraceSnapshot::default();
    ref_snap.life.insert("p1".to_owned(), 20);
    ref_snap
        .zone_counts
        .insert(("p1".to_owned(), TraceZone::Graveyard), 2);
    ref_snap
        .permanent_counts
        .insert(("p1".to_owned(), "Sol Ring".to_owned()), 1);
    ref_snap.counters.insert(
        ("p1".to_owned(), "Sol Ring".to_owned(), "charge".to_owned()),
        3,
    );
    ref_snap.winner = Some("p1".to_owned());

    let mut cand_snap = ref_snap.clone();
    cand_snap
        .zone_counts
        .insert(("p1".to_owned(), TraceZone::Graveyard), 1);
    cand_snap
        .permanent_counts
        .insert(("p1".to_owned(), "Sol Ring".to_owned()), 0);
    cand_snap.counters.insert(
        ("p1".to_owned(), "Sol Ring".to_owned(), "charge".to_owned()),
        1,
    );
    cand_snap.winner = Some("p2".to_owned());

    let diff = compare_snapshots("ref", &ref_snap, "cand", &cand_snap);
    assert!(!diff.parity_passed);
    assert_eq!(diff.divergences.len(), 4);
    assert_eq!(
        diff.first_divergence.unwrap().kind,
        DivergenceKind::ZoneCount
    );
}

#[test]
fn verify_trace_assertions_reports_exact_mismatches() {
    let trace = parse_xmage_java_test(XMAGE_1V1_BOLT_COMBAT_TEST).expect("xmage");
    let mut snap = trace.simulate_snapshot();
    snap.life.insert("playerB".to_owned(), 19);
    let failures = verify_trace_assertions(&trace, &snap);
    assert!(
        failures
            .iter()
            .any(|f| f.kind == DivergenceKind::LifeTotal && f.key == "life:playerB")
    );
    assert!(failures.iter().any(|f| f.kind == DivergenceKind::ZoneCount));
}

#[test]
fn fail_closed_on_empty_inputs_across_all_parsers() {
    assert!(matches!(
        parse_xmage_java_test("   \n\t "),
        Err(XmageOracleError::EmptyInput { .. })
    ));
    assert!(matches!(
        parse_card_forge_log("f", "F", ""),
        Err(XmageOracleError::EmptyInput { .. })
    ));
    assert!(matches!(
        parse_mtgo_mort_log("m", "M", "  "),
        Err(XmageOracleError::EmptyInput { .. })
    ));
    assert!(matches!(
        parse_cockatrice_log("c", "C", "\n"),
        Err(XmageOracleError::EmptyInput { .. })
    ));
}

#[test]
fn fail_closed_on_xmage_unknown_zone_phase_player_and_integer() {
    let bad_zone = "addCard(Zone.ANTE, playerA, \"Black Lotus\");";
    assert!(matches!(
        parse_xmage_java_test(bad_zone),
        Err(XmageOracleError::UnknownZone { .. })
    ));

    let bad_phase = "setStopAt(1, PhaseStep.BOGUS_STEP);";
    assert!(matches!(
        parse_xmage_java_test(bad_phase),
        Err(XmageOracleError::UnknownPhase { .. })
    ));

    let bad_player = "assertLife(playerZ, 20);";
    assert!(matches!(
        parse_xmage_java_test(bad_player),
        Err(XmageOracleError::UnknownPlayer { .. })
    ));

    let bad_int = "assertLife(playerA, twenty);";
    assert!(matches!(
        parse_xmage_java_test(bad_int),
        Err(XmageOracleError::InvalidInteger { .. })
    ));
}

#[test]
fn fail_closed_on_xmage_syntax_and_arity_errors() {
    let unterminated_str = "addCard(Zone.HAND, playerA, \"Lightning Bolt);";
    assert!(matches!(
        parse_xmage_java_test(unterminated_str),
        Err(XmageOracleError::SyntaxError { .. })
    ));

    let wrong_arity = "assertLife(playerA);";
    assert!(matches!(
        parse_xmage_java_test(wrong_arity),
        Err(XmageOracleError::InvalidArgument { .. })
    ));

    let unterminated_comment = "/* never closed\nassertLife(playerA, 20);";
    assert!(matches!(
        parse_xmage_java_test(unterminated_comment),
        Err(XmageOracleError::SyntaxError { .. })
    ));
}

#[test]
fn fail_closed_on_unrecognized_log_lines() {
    assert!(matches!(
        parse_card_forge_log("f", "F", "just some random chatter"),
        Err(XmageOracleError::NoEventsParsed { .. })
    ));
    assert!(matches!(
        parse_mtgo_mort_log("m", "M", "nothing recognizable here"),
        Err(XmageOracleError::NoEventsParsed { .. })
    ));
    assert!(matches!(
        parse_cockatrice_log("c", "C", "hello world"),
        Err(XmageOracleError::NoEventsParsed { .. })
    ));
}

#[test]
fn canonical_digest_is_deterministic_across_repeated_parses() {
    let a = parse_xmage_java_test(XMAGE_1V1_BOLT_COMBAT_TEST).expect("parse a");
    let b = parse_xmage_java_test(XMAGE_1V1_BOLT_COMBAT_TEST).expect("parse b");
    assert_eq!(a.canonical_digest().unwrap(), b.canonical_digest().unwrap());
}

#[test]
fn oracle_bridge_compiles_rules_text_coverage() {
    let metrics = OracleTrace::compile_oracle_coverage(
        "Lightning Bolt deals 3 damage to any target.\nWhenever a creature dies, draw a card.",
    );
    assert!(metrics.total_clauses >= 2);
    assert!(metrics.coverage_pct > 0.0);
}

#[test]
fn showcase_report_and_json_round_trip() {
    let report = run_xmage_log_oracle_showcase_result().expect("showcase succeeds");
    assert_eq!(report.schema_version, 1);
    assert_eq!(report.fixtures_parsed, 6);
    assert_eq!(report.xmage_scenarios_transpiled, 2);
    assert!(report.cross_log_parity_passed);
    assert!(report.divergence_detection_verified);
    assert!(report.sample_first_divergence.is_some());
    assert!(report.total_events > 30);
    assert!(report.total_assertions >= 10);
    assert_ne!(report.report_digest, 0);

    let report2 = run_xmage_log_oracle_showcase();
    assert_eq!(report.report_digest, report2.report_digest);

    let json = run_xmage_log_oracle_showcase_json().expect("showcase json serializes");
    assert!(json.contains("\"cross_log_parity_passed\": true"));
    assert!(json.contains("\"divergence_detection_verified\": true"));
}
