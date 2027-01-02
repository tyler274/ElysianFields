#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::ir::{TraceAssertion, TraceZone};
use ef_xmage_log_oracle::xmage_dsl::{
    expand_bounded_for_loops, inline_private_helpers, lower_assert_equals_expr,
    lower_assert_true_expr, lower_safe_run_code_lambda, parse_xmage_java_test,
};

#[test]
fn varargs_helper_inlining_expands_for_each_length_and_empty_args() {
    let src = r#"
public class DrawTest extends CardTestPlayerBase {
    private void testSingle(String cardDraw, int handA, String... choices) {
        addCard(Zone.HAND, playerA, cardDraw);
        for (String choice : choices) {
            setChoice(playerA, choice);
        }
        assertHandCount(playerA, handA);
    }

    @Test
    public void testTwoChoices() {
        testSingle("Brainstorm", 3, "Island", "Plains");
    }

    @Test
    public void testZeroChoices() {
        testSingle("Opt", 2);
    }
}
"#;
    let inlined = inline_private_helpers(src);
    assert!(inlined.contains("new String[]{\"Island\", \"Plains\"}"));
    assert!(inlined.contains("new String[]{}"));

    let numbered: Vec<(usize, String)> = inlined
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.to_owned()))
        .collect();
    let expanded: Vec<String> = expand_bounded_for_loops(&numbered, &BTreeMap::new())
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    let joined = expanded.join("\n");
    assert!(joined.contains("setChoice(playerA, \"Island\");"));
    assert!(joined.contains("setChoice(playerA, \"Plains\");"));
    assert!(!joined.contains("for (String choice"));
}

#[test]
fn varargs_helper_fails_closed_on_bare_varargs_forwarding() {
    let src = r#"
public class ForwardTest extends CardTestPlayerBase {
    private void helper(String... items) {
        otherMethod(items);
    }

    @Test
    public void testCall() {
        helper("a", "b");
    }
}
"#;
    let inlined = inline_private_helpers(src);
    assert!(inlined.contains("helper(\"a\", \"b\");"));
    assert!(!inlined.contains("otherMethod(items)"));
}

#[test]
fn helper_inlining_supports_static_boxed_multiline_and_next_line_brace() {
    let src = r#"
public class MultiSigTest extends CardTestPlayerBase {
    private static void setupLots(
            String card,
            Integer count,
            Boolean tapped,
            Long life,
            TestPlayer p,
            Zone z,
            PhaseStep step,
            int turn
    )
    {
        addCard(z, p, card, count, tapped);
        setLife(p, life);
        setStopAt(turn, step);
    }

    public void doNotDrop() {
        setLife(playerA, 15);
    }

    @Test
    public void testCase() {
        setupLots("Forest", 2, false, 18, playerA, Zone.BATTLEFIELD, PhaseStep.END_TURN, 1);
    }
}
"#;
    let inlined = inline_private_helpers(src);
    assert!(inlined.contains("addCard(Zone.BATTLEFIELD, playerA, \"Forest\", 2, false);"));
    assert!(inlined.contains("setLife(playerA, 18);"));
    assert!(inlined.contains("public void doNotDrop()"));
}

#[test]
fn const_if_handles_bool_string_objects_equals_else_if_and_ternary() {
    let lines = vec![
        (1, "final boolean flag = true;".to_owned()),
        (2, "final String name = \"Alpha\";".to_owned()),
        (
            3,
            "final int base = Math.max(1, Math.min(3, Math.abs(-2)));".to_owned(),
        ),
        (4, "if (Objects.equals(name, \"Beta\")) {".to_owned()),
        (5, "    assertLife(playerA, 1);".to_owned()),
        (
            6,
            "} else if (name.equalsIgnoreCase(\"alpha\") && flag) {".to_owned(),
        ),
        (7, "    assertLife(playerA, 20 - base);".to_owned()),
        (8, "} else {".to_owned()),
        (9, "    assertLife(playerA, 99);".to_owned()),
        (10, "}".to_owned()),
        (
            11,
            "assertPermanentCount(playerA, \"Lion\", flag ? 1 : 0);".to_owned(),
        ),
        (
            12,
            "for (var x : ImmutableList.of(name, \"Gamma\")) { setChoice(playerA, x); }".to_owned(),
        ),
    ];
    let expanded: Vec<String> = expand_bounded_for_loops(&lines, &BTreeMap::new())
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    let joined = expanded.join("\n");
    assert!(joined.contains("assertLife(playerA, 20 - base);"));
    assert!(!joined.contains("assertLife(playerA, 1);"));
    assert!(!joined.contains("assertLife(playerA, 99);"));
    assert!(joined.contains("assertPermanentCount(playerA, \"Lion\", 1);"));
    assert!(joined.contains("setChoice(playerA, \"Alpha\");"));
    assert!(joined.contains("setChoice(playerA, \"Gamma\");"));

    // Unknown `else if` condition must fail closed (no branch folded).
    let unknown_lines = vec![
        (1, "if (false) {".to_owned()),
        (2, "    assertLife(playerA, 1);".to_owned()),
        (3, "} else if (runtimeFlag) {".to_owned()),
        (4, "    assertLife(playerA, 2);".to_owned()),
        (5, "} else {".to_owned()),
        (6, "    assertLife(playerA, 3);".to_owned()),
        (7, "}".to_owned()),
    ];
    let unknown_out: Vec<String> = expand_bounded_for_loops(&unknown_lines, &BTreeMap::new())
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    assert_eq!(unknown_out.len(), 7);
    assert!(unknown_out[2].contains("runtimeFlag"));
}

#[test]
fn assert_helpers_and_run_code_support_swapped_objects_equals_and_info_param() {
    let players = vec!["playerA".to_owned(), "playerB".to_owned()];
    let mut perms = BTreeMap::new();
    perms.insert(
        "bear".to_owned(),
        ("Grizzly Bears".to_owned(), Some("playerA".to_owned())),
    );
    let ints = BTreeMap::new();

    // Swapped `(actual, expected)` order in assertEquals.
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "playerA.getHand().getCardList().size()".to_owned(),
                "3".to_owned()
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::HandCount {
            player: "playerA".to_owned(),
            expected: 3,
        })
    );

    // `CounterType.P1P1.getName()` suffix stripping.
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "2".to_owned(),
                "bear.getCounters(currentGame).getCount(CounterType.P1P1.getName())".to_owned()
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::CounterCount {
            player: "playerA".to_owned(),
            card_name: "Grizzly Bears".to_owned(),
            counter_kind: "P1P1".to_owned(),
            expected: 2,
        })
    );

    // `Objects.equals` inside assertTrue.
    assert_eq!(
        lower_assert_true_expr(
            &["Objects.equals(playerB.getLife(), 17)".to_owned()],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::Life {
            player: "playerB".to_owned(),
            expected: 17,
        })
    );

    // `runCode` lambda using `info` label arg, local boolean, and `CounterType.X.getName()`.
    let stmt = r#"runCode("check", 1, PhaseStep.END_TURN, playerA, (info, p, g) -> {
        final boolean ok = true;
        Assert.assertEquals(info, 19, p.getLife());
        assertCounterCount(p, "Grizzly Bears", CounterType.P1P1.getName(), 1);
    });"#;
    assert_eq!(
        lower_safe_run_code_lambda(stmt, &players, &perms, &ints),
        Some(vec![
            TraceAssertion::Life {
                player: "playerA".to_owned(),
                expected: 19,
            },
            TraceAssertion::CounterCount {
                player: "playerA".to_owned(),
                card_name: "Grizzly Bears".to_owned(),
                counter_kind: "P1P1".to_owned(),
                expected: 1,
            },
        ])
    );

    // `parse_xmage_java_test` wires `Assert.assertFalse` and derived int constants.
    let java = r#"
public class NegTest extends CardTestPlayerBase {
    @Test
    public void testNeg() {
        final int base = 18;
        final int target = base + 2;
        addCard(Zone.HAND, playerA, "Plains");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        Assert.assertFalse("not 10", playerA.getLife() != target);
        Assert.assertTrue("empty", currentGame.getExile().getCardList().isEmpty());
    }
}
"#;
    let trace = parse_xmage_java_test(java).expect("parse should succeed");
    assert!(trace.assertions.contains(&TraceAssertion::Life {
        player: "playerA".to_owned(),
        expected: 20,
    }));
    assert!(trace.assertions.contains(&TraceAssertion::ZoneCardCount {
        player: "playerA".to_owned(),
        zone: TraceZone::Exile,
        card_name: None,
        expected: 0,
    }));
}

#[test]
fn varargs_resolves_class_string_consts_and_inlines_multiline_calls() {
    let src = r#"
public class ConstVarargsTest extends CardTestPlayerBase {
    private static final String cardOne = "Opt";
    private static final String cardTwo = "Preordain";

    private void runPair(
            String first,
            int handA,
            String... picks
    ) {
        addCard(Zone.HAND, playerA, first);
        for (String pick : picks) {
            setChoice(playerA, pick);
        }
        assertHandCount(playerA, handA);
    }

    @Test
    public void testMultiLineCall() {
        runPair(cardOne, 2,
                cardOne, cardTwo);
    }
}
"#;
    let inlined = inline_private_helpers(src);
    assert!(inlined.contains("new String[]{\"Opt\", \"Preordain\"}"));

    let numbered: Vec<(usize, String)> = inlined
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.to_owned()))
        .collect();
    let expanded: Vec<String> = expand_bounded_for_loops(&numbered, &BTreeMap::new())
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    let joined = expanded.join("\n");
    assert!(joined.contains("setChoice(playerA, \"Opt\");"));
    assert!(joined.contains("setChoice(playerA, \"Preordain\");"));
    assert!(!joined.contains("for (String pick"));
}

#[test]
fn review_m1_m2_m3_varargs_boundaries_overload_collision_and_nested_ternary() {
    // M1: suffix-shared identifiers must stay intact, and `: cards )` with spaces expands.
    let m1_src = r#"
public class VarargsBoundaryTest extends CardTestPlayerBase {
    private void checkCards(String... cards) {
        assertEquals(my_cards.length, cards.length);
        assertEquals(my_cards[0], cards[0]);
        for (String c : cards ) {
            setChoice(playerA, c);
        }
    }

    @Test
    public void testCase() {
        checkCards("Opt", "Island");
    }
}
"#;
    let m1_inlined = inline_private_helpers(m1_src);
    assert!(m1_inlined.contains("assertEquals(my_cards.length, 2);"));
    assert!(m1_inlined.contains("assertEquals(my_cards[0], \"Opt\");"));
    assert!(m1_inlined.contains("new String[]{\"Opt\", \"Island\"}"));

    // M2: same-name fixed-arity + varargs overloads must both stay un-inlined.
    let m2_src = r#"
public class OverloadCollisionTest extends CardTestPlayerBase {
    private void check(String card, int count) {
        addCard(Zone.HAND, playerA, card, count);
    }

    private void check(String card, String... choices) {
        addCard(Zone.HAND, playerA, card);
        for (String choice : choices) {
            setChoice(playerA, choice);
        }
    }

    @Test
    public void testCall() {
        check("Opt", "Island");
    }
}
"#;
    let m2_inlined = inline_private_helpers(m2_src);
    assert!(m2_inlined.contains("private void check(String card, int count)"));
    assert!(m2_inlined.contains("private void check(String card, String... choices)"));
    assert!(m2_inlined.contains("check(\"Opt\", \"Island\");"));

    // M3: nested ternaries split at balanced `?`/`:` depth 0.
    let m3_lines = vec![
        (
            1,
            "assertPermanentCount(playerA, \"Lion\", true ? false ? 1 : 2 : 3);".to_owned(),
        ),
        (
            2,
            "assertPermanentCount(playerA, \"Bear\", false ? true ? 1 : 2 : 3);".to_owned(),
        ),
        (
            3,
            "assertPermanentCount(playerA, \"Elf\", true ? runtimeFlag ? 4 : 5 : 6);".to_owned(),
        ),
    ];
    let m3_out: Vec<String> = expand_bounded_for_loops(&m3_lines, &BTreeMap::new())
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    assert_eq!(m3_out[0], "assertPermanentCount(playerA, \"Lion\", 2);");
    assert_eq!(m3_out[1], "assertPermanentCount(playerA, \"Bear\", 3);");
    assert_eq!(
        m3_out[2],
        "assertPermanentCount(playerA, \"Elf\", true ? runtimeFlag ? 4 : 5 : 6);"
    );
}
