#![forbid(unsafe_code)]
//! Integration tests for bulk Java test DSL lowering and AI harness parsing:
//! - `lower_assert_true_expr` / `lower_assert_false_expr` negation & `.equals(...)`
//! - `lower_safe_run_code_lambda` local `String` propagation, `assertFalse`,
//!   `assertPermanentCount`, `assertPowerToughness`, `assertWonTheGame`,
//!   `assertExileCount(card, n)`, and `CounterType.getByName(...)`
//! - `inline_private_helpers` multi-line signatures, `TestPlayer` params,
//!   `protected`/`public` parameterized helpers (preserving zero-arg `public void`)
//! - `parse_string_const_decl`
//! - `AiTestClassKind`, `AiHarnessOp`, `parse_ai_test_class_kind`,
//!   `parse_ai_harness_op`, `extract_ai_harness_ops`, `parse_xmage_ai_test_summary`

use std::collections::BTreeMap;
use std::path::Path;

use ef_xmage_log_oracle::ir::{TraceAssertion, TracePhase, TraceZone};
use ef_xmage_log_oracle::xmage_dsl::{
    AiHarnessOp, AiTestClassKind, extract_ai_harness_ops, inline_private_helpers,
    lower_assert_false_expr, lower_assert_true_expr, lower_safe_run_code_lambda,
    parse_ai_harness_op, parse_ai_test_class_kind, parse_string_const_decl,
    parse_xmage_ai_test_summary,
};

#[test]
fn assert_true_and_false_lower_equals_and_negations() {
    let players = vec!["playerA".to_owned(), "playerB".to_owned()];
    let perms = BTreeMap::new();
    let ints = BTreeMap::from([("expected".to_owned(), 17_i64)]);

    assert_eq!(
        lower_assert_true_expr(
            &["playerA.getLife().equals(expected)".to_owned()],
            &players,
            &perms,
            &ints
        ),
        Some(TraceAssertion::Life {
            player: "playerA".to_owned(),
            expected: 17,
        })
    );
    assert_eq!(
        lower_assert_false_expr(
            &[
                "\"life mismatch\"".to_owned(),
                "playerB.getLife() != 15".to_owned()
            ],
            &players,
            &perms,
            &ints
        ),
        Some(TraceAssertion::Life {
            player: "playerB".to_owned(),
            expected: 15,
        })
    );
    assert_eq!(
        lower_assert_false_expr(
            &["!playerA.getHand().isEmpty()".to_owned()],
            &players,
            &perms,
            &ints
        ),
        Some(TraceAssertion::HandCount {
            player: "playerA".to_owned(),
            expected: 0,
        })
    );
    assert_eq!(
        lower_assert_true_expr(
            &["!(playerA.getGraveyard().size() != 2)".to_owned()],
            &players,
            &perms,
            &ints
        ),
        Some(TraceAssertion::GraveyardCount {
            player: "playerA".to_owned(),
            expected: 2,
        })
    );
    // Ambiguous / non-equality boolean checks must fail closed.
    assert_eq!(
        lower_assert_false_expr(&["playerA.hasWon()".to_owned()], &players, &perms, &ints),
        None
    );
}

#[test]
fn safe_run_code_lambda_supports_string_vars_extended_assertions_and_assert_false() {
    let players = vec!["playerA".to_owned(), "playerB".to_owned()];
    let perms = BTreeMap::new();
    let ints = BTreeMap::from([("n".to_owned(), 2_i64)]);
    let stmt = r#"
        runCode("check state", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, p, g) -> {
            final String card = "Grizzly Bears";
            assertPermanentCount(p, card, 1);
            assertPowerToughness(p, card, 2, 2);
            assertCounterCount(p, card, CounterType.getByName("+1/+1"), n);
            assertExileCount(card, 1);
            Assert.assertFalse("life", p.getLife() != 20);
            assertWonTheGame(p);
        });
    "#;
    let lowered =
        lower_safe_run_code_lambda(stmt, &players, &perms, &ints).expect("lower safe runCode");
    assert_eq!(
        lowered,
        vec![
            TraceAssertion::PermanentCount {
                player: "playerA".to_owned(),
                card_name: "Grizzly Bears".to_owned(),
                expected: 1,
            },
            TraceAssertion::PowerToughness {
                player: "playerA".to_owned(),
                card_name: "Grizzly Bears".to_owned(),
                power: 2,
                toughness: 2,
            },
            TraceAssertion::CounterCount {
                player: "playerA".to_owned(),
                card_name: "Grizzly Bears".to_owned(),
                counter_kind: "+1/+1".to_owned(),
                expected: 2,
            },
            TraceAssertion::ZoneCardCount {
                player: "playerA".to_owned(),
                zone: TraceZone::Exile,
                card_name: Some("Grizzly Bears".to_owned()),
                expected: 1,
            },
            TraceAssertion::Life {
                player: "playerA".to_owned(),
                expected: 20,
            },
            TraceAssertion::Winner {
                player: "playerA".to_owned(),
            },
        ]
    );

    // Mutating call inside lambda still fails closed.
    let mutating = r#"runCode("mutate", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (i, p, g) -> g.setDaytime(true));"#;
    assert!(lower_safe_run_code_lambda(mutating, &players, &perms, &ints).is_none());
}

#[test]
fn inline_helpers_handles_testplayer_multiline_and_parameterized_public_helpers() {
    let src = r#"
        public class HelperWaveTest extends CardTestPlayerBase {
            private void makeTester(TestPlayer player) {
                assertLife(player, 20);
            }
            private void expectedMulti(
                String card,
                int count
            ) {
                addCard(Zone.HAND, playerA, card, count);
            }
            public void doStep(int n) {
                assertHandCount(playerA, n);
            }
            public void untestableHelper() {
                assertLife(playerB, 10);
            }
            @Test
            public void testRun() {
                makeTester(playerA);
                expectedMulti("Island", 2);
                doStep(2);
            }
        }
    "#;
    let out = inline_private_helpers(src);
    assert!(out.contains("assertLife(playerA, 20);"), "{out}");
    assert!(
        out.contains("addCard(Zone.HAND, playerA, \"Island\", 2);"),
        "{out}"
    );
    assert!(out.contains("assertHandCount(playerA, 2);"), "{out}");
    // Zero-arg public void method must NOT be dropped.
    assert!(out.contains("public void untestableHelper()"), "{out}");
}

#[test]
fn parse_string_const_decl_extracts_literals() {
    assert_eq!(
        parse_string_const_decl("private static final String bolt = \"Lightning Bolt\";"),
        Some(("bolt".to_owned(), "Lightning Bolt".to_owned()))
    );
    assert_eq!(parse_string_const_decl("String x = otherVar;"), None);
}

#[test]
fn ai_harness_parser_lowers_all_base_classes_and_ops() {
    let samples = [
        ("CardTestPlayerBaseAI", AiTestClassKind::PlayerBaseAi),
        (
            "CardTestPlayerBaseWithAIHelps",
            AiTestClassKind::PlayerBaseWithAiHelps,
        ),
        (
            "CardTestPlayerBaseWithMonteCarloAIHelps",
            AiTestClassKind::PlayerBaseWithMonteCarloAiHelps,
        ),
        (
            "CardTestCommander4PlayersWithAIHelps",
            AiTestClassKind::Commander4PlayersWithAiHelps,
        ),
        (
            "CardTestCommander4Players",
            AiTestClassKind::Commander4Players,
        ),
        ("CardTestPlayerBase", AiTestClassKind::PlayerBase),
    ];
    for (cls, expected) in samples {
        let src = format!("public class DemoTest extends {cls} {{}}");
        assert_eq!(parse_ai_test_class_kind(&src), Some(expected));
    }

    let ints = BTreeMap::from([("T".to_owned(), 3_i64)]);
    assert_eq!(
        parse_ai_harness_op("aiPlayStep(T, PhaseStep.DECLARE_BLOCKERS, playerB);", &ints),
        Some(AiHarnessOp::AiPlayStep {
            turn: 3,
            phase: TracePhase::DeclareBlockers,
            player: "playerB".to_owned(),
        })
    );
    assert_eq!(
        parse_ai_harness_op(
            "aiPlayPriority(1, PhaseStep.PRECOMBAT_MAIN, playerA);",
            &ints
        ),
        Some(AiHarnessOp::AiPlayPriority {
            turn: 1,
            phase: TracePhase::PrecombatMain,
            player: "playerA".to_owned(),
        })
    );
    assert_eq!(
        parse_ai_harness_op("aiPlayStack(2, PhaseStep.END_TURN, playerC);", &ints),
        Some(AiHarnessOp::AiPlayStack {
            turn: 2,
            phase: TracePhase::End,
            player: "playerC".to_owned(),
        })
    );
    assert_eq!(
        parse_ai_harness_op("setStrictChooseMode(true);", &ints),
        Some(AiHarnessOp::SetStrictChooseMode { enabled: true })
    );
    assert!(matches!(
        parse_ai_harness_op("checkAIPlayable(\"ok\", 1, PhaseStep.PRECOMBAT_MAIN, playerA);", &ints),
        Some(AiHarnessOp::CheckAi { ref method_name, turn: Some(1), .. })
            if method_name == "checkAIPlayable"
    ));

    let java = r#"
        public class SampleAiTest extends CardTestPlayerBaseWithAIHelps {
            private static final int TURN = 1;
            @Test
            public void testBlock() {
                setStrictChooseMode(true);
                aiPlayStep(TURN, PhaseStep.DECLARE_BLOCKERS, playerB);
                aiPlayPriority(TURN, PhaseStep.PRECOMBAT_MAIN, playerA);
            }
        }
    "#;
    let ops = extract_ai_harness_ops(java);
    assert_eq!(ops.len(), 3);
    let summary = parse_xmage_ai_test_summary(java);
    assert_eq!(
        summary.class_kind,
        Some(AiTestClassKind::PlayerBaseWithAiHelps)
    );
    assert_eq!(summary.total_test_methods, 1);
    assert_eq!(summary.lowered_test_methods, 1);
    assert_eq!(summary.ops.len(), 3);
}

#[test]
fn ai_corpus_lowering_coverage_when_env_provided() {
    let Some(base) = std::env::var_os("EF_MAGE_TESTS_DIR") else {
        return;
    };
    let ai_dir = Path::new(&base).join("AI");
    if !ai_dir.is_dir() {
        return;
    }
    let mut files = 0usize;
    let mut total_tests = 0usize;
    let mut lowered_tests = 0usize;
    let mut total_ops = 0usize;

    fn visit(
        dir: &Path,
        files: &mut usize,
        total_tests: &mut usize,
        lowered_tests: &mut usize,
        total_ops: &mut usize,
    ) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, files, total_tests, lowered_tests, total_ops);
            } else if path.extension().and_then(|e| e.to_str()) == Some("java") {
                let Ok(src) = std::fs::read_to_string(&path) else {
                    continue;
                };
                *files += 1;
                let s = parse_xmage_ai_test_summary(&src);
                *total_tests += s.total_test_methods;
                *lowered_tests += s.lowered_test_methods;
                *total_ops += s.ops.len();
            }
        }
    }

    visit(
        &ai_dir,
        &mut files,
        &mut total_tests,
        &mut lowered_tests,
        &mut total_ops,
    );
    println!(
        "AI_CORPUS_SUMMARY files={files} total_tests={total_tests} lowered_tests={lowered_tests} ops={total_ops}"
    );
    assert!(files >= 29);
    assert!(
        lowered_tests == total_tests,
        "lowered {lowered_tests} / {total_tests}"
    );
}
