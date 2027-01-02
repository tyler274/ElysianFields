//! Wave G206.1 unit & integration tests for `ef_xmage_log_oracle::xmage_dsl`
//! lowering enhancements (loops, arrays, getters, private helper inlining, and
//! assertion-only `runCode` lambdas).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::ir::{TraceAssertion, TraceEvent, TraceZone};
use ef_xmage_log_oracle::xmage_dsl::{
    MAX_FOR_LOOP_TOTAL_EMITTED, expand_bounded_for_loops, inline_private_helpers,
    lower_assert_equals_expr, lower_assert_true_expr, lower_safe_run_code_lambda,
    parse_int_const_decl, parse_permanent_lookup_decl, parse_xmage_java_test,
};

fn players_2p() -> Vec<String> {
    vec!["playerA".to_owned(), "playerB".to_owned()]
}

#[test]
fn parse_int_const_decl_handles_static_visibility_and_arithmetic() {
    assert_eq!(
        parse_int_const_decl("static final int LIMIT = 4;"),
        Some(("LIMIT".to_owned(), 4))
    );
    assert_eq!(
        parse_int_const_decl("private static final int TOTAL = (2 + 3) * 4 - 1;"),
        Some(("TOTAL".to_owned(), 19))
    );
    assert_eq!(
        parse_int_const_decl("int delta = (int) -7;"),
        Some(("delta".to_owned(), -7))
    );
    assert_eq!(
        parse_int_const_decl("int overflow = 9223372036854775807 + 1;"),
        None
    );
    assert_eq!(parse_int_const_decl("int bad = foo();"), None);
}

#[test]
fn parse_permanent_lookup_decl_accepts_three_arg_assert_exist_flag() {
    let mut strings = BTreeMap::new();
    strings.insert("cardVar".to_owned(), "Silvercoat Lion".to_owned());
    assert_eq!(
        parse_permanent_lookup_decl(
            "Permanent p = getPermanent(\"Grizzly Bears\", playerA, false);",
            &strings
        ),
        Some((
            "p".to_owned(),
            "Grizzly Bears".to_owned(),
            Some("playerA".to_owned())
        ))
    );
    assert_eq!(
        parse_permanent_lookup_decl(
            "final Permanent q = getPermanent(cardVar, playerB.getId(), true);",
            &strings
        ),
        Some((
            "q".to_owned(),
            "Silvercoat Lion".to_owned(),
            Some("playerB".to_owned())
        ))
    );
    assert!(
        parse_permanent_lookup_decl(
            "Permanent bad = getPermanent(\"Grizzly Bears\", playerA, maybe);",
            &strings
        )
        .is_none()
    );
}

#[test]
fn expand_loops_handles_stepped_descending_braceless_and_next_line_brace() {
    let lines = vec![
        (
            1,
            "for (int i = 0; i < 6; i += 2) addCard(Zone.HAND, playerA, \"Forest\", 1);".to_owned(),
        ),
        (2, "for (int j = 4; j >= 2; j -= 1)".to_owned()),
        (3, "{".to_owned()),
        (4, "    assertLife(playerB, j);".to_owned()),
        (5, "}".to_owned()),
    ];
    let out = expand_bounded_for_loops(&lines, &BTreeMap::new());
    let text: Vec<&str> = out.iter().map(|(_, l)| l.trim()).collect();
    assert_eq!(
        text,
        vec![
            "addCard(Zone.HAND, playerA, \"Forest\", 1);",
            "addCard(Zone.HAND, playerA, \"Forest\", 1);",
            "addCard(Zone.HAND, playerA, \"Forest\", 1);",
            "assertLife(playerB, 4);",
            "assertLife(playerB, 3);",
            "assertLife(playerB, 2);",
        ]
    );
}

#[test]
fn expand_loops_handles_foreach_arrays_lists_and_indexed_length() {
    let lines = vec![
        (1, "String[] lands = new String[]{\"Plains\", \"Island\"};".to_owned()),
        (2, "for (int i = 0; i < lands.length; i++) { addCard(Zone.BATTLEFIELD, playerA, lands[i]); }".to_owned()),
        (3, "for (String c : Arrays.asList(\"Mountain\", \"Swamp\")) { addCard(Zone.HAND, playerA, c); }".to_owned()),
        (4, "for (Player p : new Player[]{playerA, playerB}) { assertLife(p, 20); }".to_owned()),
        (5, "for (int n : new int[]{1, 3}) { assertHandCount(playerA, n); }".to_owned()),
    ];
    let out = expand_bounded_for_loops(&lines, &BTreeMap::new());
    let expanded: Vec<&str> = out.iter().skip(1).map(|(_, l)| l.trim()).collect();
    assert_eq!(
        expanded,
        vec![
            "addCard(Zone.BATTLEFIELD, playerA, \"Plains\");",
            "addCard(Zone.BATTLEFIELD, playerA, \"Island\");",
            "addCard(Zone.HAND, playerA, \"Mountain\");",
            "addCard(Zone.HAND, playerA, \"Swamp\");",
            "assertLife(playerA, 20);",
            "assertLife(playerB, 20);",
            "assertHandCount(playerA, 1);",
            "assertHandCount(playerA, 3);",
        ]
    );
}

#[test]
fn expand_loops_rejects_oversized_step_and_preserves_cap_overflow() {
    let bad_step = vec![(
        1,
        "for (int i = 0; i < 100; i += 20) { assertLife(playerA, i); }".to_owned(),
    )];
    assert_eq!(
        expand_bounded_for_loops(&bad_step, &BTreeMap::new()),
        bad_step
    );

    let mut big = Vec::new();
    for k in 0..9 {
        big.push((k + 1, "assertLife(playerA, i);".to_owned()));
    }
    let mut loop_lines = vec![(1, "for (int i = 0; i < 32; i++) {".to_owned())];
    loop_lines.extend(big);
    loop_lines.push((11, "}".to_owned()));
    let expanded = expand_bounded_for_loops(&loop_lines, &BTreeMap::new());
    assert!(expanded.len() <= MAX_FOR_LOOP_TOTAL_EMITTED);
    assert_eq!(expanded, loop_lines);
}

#[test]
fn lower_assert_equals_and_true_support_extended_getters_and_expressions() {
    let players = players_2p();
    let perms = BTreeMap::new();
    let mut ints = BTreeMap::new();
    ints.insert("BASE".to_owned(), 20);

    // Concatenated message + arithmetic expected + state player getter
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "\"life on turn \" + i".to_owned(),
                "BASE - 3".to_owned(),
                "currentGame.getState().getPlayer(playerA.getId()).getLife()".to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::Life {
            player: "playerA".to_owned(),
            expected: 17,
        })
    );

    // .getCards(currentGame).size() and .count(null, currentGame)
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "(int) 2".to_owned(),
                "playerB.getHand().getCards(currentGame).size()".to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::HandCount {
            player: "playerB".to_owned(),
            expected: 2,
        })
    );
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "1".to_owned(),
                "playerA.getGraveyard().count(null, currentGame)".to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::GraveyardCount {
            player: "playerA".to_owned(),
            expected: 1,
        })
    );
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "4".to_owned(),
                "playerA.getLibrary().getCardList().size()".to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::ZoneCardCount {
            player: "playerA".to_owned(),
            zone: TraceZone::Library,
            card_name: None,
            expected: 4,
        })
    );
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "2".to_owned(),
                "currentGame.getExile().getCardsInRange(currentGame, playerB.getId()).size()"
                    .to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::ZoneCardCount {
            player: "playerB".to_owned(),
            zone: TraceZone::Exile,
            card_name: None,
            expected: 2,
        })
    );

    // Inline getPermanent counter getter with CounterType.getByName
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "3".to_owned(),
                "getPermanent(\"Saga Card\", playerA).getCounters(currentGame).getCount(CounterType.getByName(\"lore\"))".to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::CounterCount {
            player: "playerA".to_owned(),
            card_name: "Saga Card".to_owned(),
            counter_kind: "lore".to_owned(),
            expected: 3,
        })
    );

    // assertTrue equality lowering
    assert_eq!(
        lower_assert_true_expr(
            &[
                "\"exact hand count\"".to_owned(),
                "playerA.getHand().size() == 5".to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::HandCount {
            player: "playerA".to_owned(),
            expected: 5,
        })
    );
    assert!(
        lower_assert_true_expr(
            &["playerA.getHand().size() > 0".to_owned()],
            &players,
            &perms,
            &ints
        )
        .is_none()
    );
}

#[test]
fn inline_private_helpers_respects_depth_cap_and_cycle_guard() {
    let src = r#"
        public class HelperInlineTest extends CardTestPlayerBase {
            private void addPair(Zone zone, Player p, String card) {
                addCard(zone, p, card, 2);
            }
            private void setupBoard(String card) {
                addPair(Zone.BATTLEFIELD, playerA, card);
            }
            private void recurse(int n) {
                recurse(n);
            }
            @Test
            public void testRun() {
                setupBoard("Forest");
                recurse(1);
                assertPermanentCount(playerA, "Forest", 2);
            }
        }
    "#;
    let inlined = inline_private_helpers(src);
    assert!(inlined.contains("addCard(Zone.BATTLEFIELD, playerA, \"Forest\", 2);"));
    // Recursive helper call remains untouched instead of hanging.
    assert!(inlined.contains("recurse(1);"));

    let trace = parse_xmage_java_test(src).expect("parse with inlined helpers");
    assert!(trace.events.contains(&TraceEvent::PlaceCard {
        zone: TraceZone::Battlefield,
        player: "playerA".to_owned(),
        card_name: "Forest".to_owned(),
        count: 2,
    }));
    assert!(trace.assertions.contains(&TraceAssertion::PermanentCount {
        player: "playerA".to_owned(),
        card_name: "Forest".to_owned(),
        expected: 2,
    }));
}

#[test]
fn lower_safe_run_code_lambda_accepts_pure_assertions_and_rejects_mutations() {
    let players = players_2p();
    let perms = BTreeMap::new();
    let ints = BTreeMap::new();

    let safe = r#"runCode("check", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, p, g) -> { Assert.assertEquals(20, playerA.getLife()); Assert.assertTrue(playerB.getHand().size() == 3); });"#;
    assert_eq!(
        lower_safe_run_code_lambda(safe, &players, &perms, &ints),
        Some(vec![
            TraceAssertion::Life {
                player: "playerA".to_owned(),
                expected: 20,
            },
            TraceAssertion::HandCount {
                player: "playerB".to_owned(),
                expected: 3,
            },
        ])
    );

    let unsafe_mut = r#"runCode("mutate", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, p, g) -> { playerA.setLife(1, currentGame, null); Assert.assertEquals(1, playerA.getLife()); });"#;
    assert!(lower_safe_run_code_lambda(unsafe_mut, &players, &perms, &ints).is_none());

    let src = format!(
        r#"
        public class RunCodeSafeTest extends CardTestPlayerBase {{
            @Test
            public void testSafeLambda() {{
                addCard(Zone.BATTLEFIELD, playerA, "Plains", 1);
                {safe}
            }}
        }}
        "#
    );
    let trace = parse_xmage_java_test(&src).expect("parse safe runCode");
    assert_eq!(trace.assertions.len(), 2);
}

#[test]
fn review_regressions_m1_m2_l1_l2() {
    // M1: same-arity overloaded helpers are marked ineligible (never silently overwritten).
    let overloaded = r#"
        public class OverloadTest extends CardTestPlayerBase {
            private void helper(String card, int n) {
                addCard(Zone.HAND, playerA, card, n);
            }
            private void helper(Player p, int n) {
                assertLife(p, n);
            }
            @Test
            public void testRun() {
                helper("Forest", 1);
                helper(playerB, 20);
            }
        }
    "#;
    let out = inline_private_helpers(overloaded);
    assert!(out.contains("helper(\"Forest\", 1);"));
    assert!(out.contains("helper(playerB, 20);"));

    // M2a + M2b: simultaneous param substitution (no swap corruption) and
    // parenthesization of non-atomic int arguments.
    let swap_and_arith = r#"
        public class SwapTest extends CardTestPlayerBase {
            private void checkSwap(Player a, Player b, int n) {
                assertLife(a, 20 - n);
                assertLife(b, n);
            }
            @Test
            public void testRun() {
                checkSwap(b, a, x + 1);
            }
        }
    "#;
    let swapped = inline_private_helpers(swap_and_arith);
    assert!(
        swapped.contains("assertLife(b, 20 - (x + 1));"),
        "{swapped}"
    );
    assert!(swapped.contains("assertLife(a, (x + 1));"), "{swapped}");

    // L1: parse_xmage_java_test preserves original source line numbers across dropped helpers.
    let line_num_src = "public class LineMapTest extends CardTestPlayerBase {\n\
        private void helper(String card) {\n\
            addCard(Zone.BATTLEFIELD, playerA, card, 1);\n\
        }\n\
        @Test\n\
        public void testRun() {\n\
            helper(\"Plains\");\n\
            assertLife(playerA, BAD_INT);\n\
        }\n\
    }\n";
    let err = parse_xmage_java_test(line_num_src).expect_err("bad int must fail");
    let err_msg = err.to_string();
    assert!(
        err_msg.contains("line 8"),
        "expected original line 8, got: {err_msg}"
    );

    // L2: excessive unary/cast chaining fails closed instead of overflowing the stack.
    let deep_neg = format!("{}1", "-".repeat(40));
    assert_eq!(parse_int_const_decl(&format!("int x = {deep_neg};")), None);
    let deep_cast = format!("{}1", "(int)".repeat(40));
    assert_eq!(parse_int_const_decl(&format!("int y = {deep_cast};")), None);
}
