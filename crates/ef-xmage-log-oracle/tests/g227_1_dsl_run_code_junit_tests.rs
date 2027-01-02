#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::xmage_dsl::{
    expand_bounded_for_loops, lower_assert_equals_expr, lower_assert_true_expr,
    lower_safe_run_code_lambda, parse_xmage_java_test,
};
use ef_xmage_log_oracle::{TraceAssertion, TraceZone};

fn players_2p() -> Vec<String> {
    vec!["playerA".to_owned(), "playerB".to_owned()]
}

#[test]
fn run_code_lambda_normalizes_game_and_player_params_and_local_decls() {
    let stmt = r#"runCode("check", 1, PhaseStep.POSTCOMBAT_MAIN, playerB, (info, p, g) -> {
        final int expected = 6 / 2;
        Permanent perm = getPermanent("Test Creature", p, true);
        Assert.assertEquals("hand", expected, p.getHandCount());
        Assert.assertEquals("exile", 0, g.getExile().getAllCards(g).size());
        Assert.assertEquals("counters", 2, perm.getCounters(g).getCount(CounterType.P1P1));
        assertLife(p, 18);
    });"#;
    let out = lower_safe_run_code_lambda(stmt, &players_2p(), &BTreeMap::new(), &BTreeMap::new())
        .expect("safe assertion-only lambda should lower");
    assert_eq!(
        out,
        vec![
            TraceAssertion::HandCount {
                player: "playerB".to_owned(),
                expected: 3,
            },
            TraceAssertion::ZoneCardCount {
                player: "playerA".to_owned(),
                zone: TraceZone::Exile,
                card_name: None,
                expected: 0,
            },
            TraceAssertion::CounterCount {
                player: "playerB".to_owned(),
                card_name: "Test Creature".to_owned(),
                counter_kind: "P1P1".to_owned(),
                expected: 2,
            },
            TraceAssertion::Life {
                player: "playerB".to_owned(),
                expected: 18,
            },
        ]
    );
}

#[test]
fn run_code_lambda_handles_braceless_and_arrow_in_label_and_fails_closed_on_mutation() {
    let braceless = r#"runCode("a->b", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, p, g) -> Assert.assertTrue("empty", g.getExile().isEmpty()));"#;
    let out =
        lower_safe_run_code_lambda(braceless, &players_2p(), &BTreeMap::new(), &BTreeMap::new())
            .expect("braceless assertion-only lambda should lower");
    assert_eq!(
        out,
        vec![TraceAssertion::ZoneCardCount {
            player: "playerA".to_owned(),
            zone: TraceZone::Exile,
            card_name: None,
            expected: 0,
        }]
    );

    let mutating = r#"runCode("mut", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, p, g) -> {
        Assert.assertEquals("life", 20, p.getLife());
        p.setLife(10, g, null);
    });"#;
    assert!(
        lower_safe_run_code_lambda(mutating, &players_2p(), &BTreeMap::new(), &BTreeMap::new())
            .is_none(),
        "mutating lambda must fail closed"
    );

    let extra_paren = r#"runCode("bad", 1, PhaseStep.PRECOMBAT_MAIN, playerA, (info, p, g) -> { Assert.assertEquals("life", 20, p.getLife()); }));"#;
    assert!(
        lower_safe_run_code_lambda(
            extra_paren,
            &players_2p(),
            &BTreeMap::new(),
            &BTreeMap::new()
        )
        .is_none(),
        "malformed trailing paren must fail closed"
    );
}

#[test]
fn junit_assert_equals_supports_concat_msg_value_of_and_3arg_get_permanent() {
    let args = vec![
        r#"card.getName() + " counters""#.to_owned(),
        "Integer.valueOf(8 % 5)".to_owned(),
        r#"(getPermanent("Alpha Bear", playerA, true).getCounters(currentGame).getCount(CounterType.P1P1))"#.to_owned(),
    ];
    let got = lower_assert_equals_expr(&args, &players_2p(), &BTreeMap::new(), &BTreeMap::new())
        .expect("assertEquals should lower");
    assert_eq!(
        got,
        TraceAssertion::CounterCount {
            player: "playerA".to_owned(),
            card_name: "Alpha Bear".to_owned(),
            counter_kind: "P1P1".to_owned(),
            expected: 3,
        }
    );

    // Numeric first arg in 3-arg assertEquals must fail closed (not treated as message).
    let ambiguous = vec![
        "1".to_owned(),
        "2".to_owned(),
        "playerA.getLife()".to_owned(),
    ];
    assert!(
        lower_assert_equals_expr(
            &ambiguous,
            &players_2p(),
            &BTreeMap::new(),
            &BTreeMap::new()
        )
        .is_none()
    );
    // Division by zero must fail closed cleanly.
    let div_zero = vec!["10 / 0".to_owned(), "playerA.getLife()".to_owned()];
    assert!(
        lower_assert_equals_expr(&div_zero, &players_2p(), &BTreeMap::new(), &BTreeMap::new())
            .is_none()
    );
}

#[test]
fn junit_assert_true_supports_is_empty_and_string_safe_eq_split() {
    let empty_hand = vec![
        "\"hand empty\"".to_owned(),
        "playerB.getHand().isEmpty()".to_owned(),
    ];
    assert_eq!(
        lower_assert_true_expr(
            &empty_hand,
            &players_2p(),
            &BTreeMap::new(),
            &BTreeMap::new()
        ),
        Some(TraceAssertion::HandCount {
            player: "playerB".to_owned(),
            expected: 0,
        })
    );

    let empty_gy = vec!["playerA.getGraveyard().isEmpty()".to_owned()];
    assert_eq!(
        lower_assert_true_expr(&empty_gy, &players_2p(), &BTreeMap::new(), &BTreeMap::new()),
        Some(TraceAssertion::GraveyardCount {
            player: "playerA".to_owned(),
            expected: 0,
        })
    );

    let empty_lib = vec!["playerA.getLibrary().getCardList().isEmpty()".to_owned()];
    assert_eq!(
        lower_assert_true_expr(
            &empty_lib,
            &players_2p(),
            &BTreeMap::new(),
            &BTreeMap::new()
        ),
        Some(TraceAssertion::ZoneCardCount {
            player: "playerA".to_owned(),
            zone: TraceZone::Library,
            card_name: None,
            expected: 0,
        })
    );

    // Negated emptiness (`>= 1`) cannot be expressed as exact equality and must fail closed.
    let non_empty = vec!["!playerA.getHand().isEmpty()".to_owned()];
    assert!(
        lower_assert_true_expr(
            &non_empty,
            &players_2p(),
            &BTreeMap::new(),
            &BTreeMap::new()
        )
        .is_none()
    );

    // `==` inside a quoted counter name must not confuse the outer equality split.
    let mut perms = BTreeMap::new();
    let _ = perms.insert(
        "c".to_owned(),
        ("Test Obj".to_owned(), Some("playerA".to_owned())),
    );
    let eq_in_str = vec![
        r#"c.getCounters(currentGame).getCount(CounterType.getByName("a==b")) == 4"#.to_owned(),
    ];
    assert_eq!(
        lower_assert_true_expr(&eq_in_str, &players_2p(), &perms, &BTreeMap::new()),
        Some(TraceAssertion::CounterCount {
            player: "playerA".to_owned(),
            card_name: "Test Obj".to_owned(),
            counter_kind: "a==b".to_owned(),
            expected: 4,
        })
    );
}

#[test]
fn for_and_const_if_folding_handles_dependent_consts_and_preserves_dynamic_if() {
    let lines: Vec<(usize, String)> = vec![
        (1, "final int base = 2;".to_owned()),
        (2, "final int limit = base + 2;".to_owned()),
        (
            3,
            "for (final int i = 0; i < limit; i++) { addCard(Zone.HAND, playerA, \"Card\");"
                .to_owned(),
        ),
        (4, "if (i % 2 == 0) {".to_owned()),
        (5, "assertHandCount(playerA, i);".to_owned()),
        (6, "} else {".to_owned()),
        (7, "assertLife(playerA, 20 - i);".to_owned()),
        (8, "}".to_owned()),
        (9, "}".to_owned()),
        (
            10,
            "if (playerA.hasLost()) { assertWon(playerB); }".to_owned(),
        ),
    ];
    let expanded = expand_bounded_for_loops(&lines, &BTreeMap::new());
    let rendered: Vec<&str> = expanded.iter().map(|(_, s)| s.trim()).collect();
    assert!(rendered.contains(&"assertHandCount(playerA, 0);"));
    assert!(rendered.contains(&"assertLife(playerA, 20 - 1);"));
    assert!(rendered.contains(&"assertHandCount(playerA, 2);"));
    assert!(rendered.contains(&"assertLife(playerA, 20 - 3);"));
    assert!(
        rendered.contains(&"if (playerA.hasLost()) { assertWon(playerB); }"),
        "dynamic if must stay verbatim"
    );

    let snippet = r#"
public class DslFoldTest extends CardTestPlayerBase {
    @Test
    public void testFolded() {
        final int n = 2;
        if (n == 2) {
            assertLife(playerA, 20);
        } else {
            assertLife(playerA, 0);
        }
    }
}
"#;
    let trace = parse_xmage_java_test(snippet).expect("parses folded snippet");
    assert_eq!(
        trace.assertions,
        vec![TraceAssertion::Life {
            player: "playerA".to_owned(),
            expected: 20,
        }]
    );
}

#[test]
fn const_if_does_not_fold_across_next_line_else_or_else_if() {
    // M1: Allman next-line `else` after multi-line `if` must remain verbatim.
    let allman: Vec<(usize, String)> = vec![
        (1, "if (true) {".to_owned()),
        (2, "assertLife(playerA, 20);".to_owned()),
        (3, "}".to_owned()),
        (4, "else {".to_owned()),
        (5, "assertLife(playerB, 0);".to_owned()),
        (6, "}".to_owned()),
    ];
    let out_allman = expand_bounded_for_loops(&allman, &BTreeMap::new());
    assert_eq!(
        out_allman, allman,
        "next-line else must leave entire if/else verbatim"
    );

    // M1: Braceless `if` followed by next-line `else` must remain verbatim.
    let braceless: Vec<(usize, String)> = vec![
        (1, "if (true) assertLife(playerA, 20);".to_owned()),
        (2, "else assertLife(playerB, 0);".to_owned()),
    ];
    let out_braceless = expand_bounded_for_loops(&braceless, &BTreeMap::new());
    assert_eq!(out_braceless, braceless);

    // M1: Single-line braced `if` followed by next-line `else` must remain verbatim.
    let single_then_else: Vec<(usize, String)> = vec![
        (1, "if (true) { assertLife(playerA, 20); }".to_owned()),
        (2, "else { assertLife(playerB, 0); }".to_owned()),
    ];
    let out_single = expand_bounded_for_loops(&single_then_else, &BTreeMap::new());
    assert_eq!(out_single, single_then_else);
}

#[test]
fn mutated_non_final_int_is_never_constant_folded_with_stale_value() {
    // M2: accumulator mutated via `++` inside an unexpanded loop must evict from int_vars.
    let inc_lines: Vec<(usize, String)> = vec![
        (1, "int errors = 0;".to_owned()),
        (
            2,
            "for (Card c : playerA.getHand()) { errors++; }".to_owned(),
        ),
        (3, "if (errors > 0) {".to_owned()),
        (4, "assertLife(playerA, 0);".to_owned()),
        (5, "}".to_owned()),
    ];
    let out_inc = expand_bounded_for_loops(&inc_lines, &BTreeMap::new());
    assert_eq!(
        out_inc, inc_lines,
        "mutated accumulator must never fold against stale initializer 0"
    );

    // M2: reassignment and compound assignment invalidate `int_vars` as well.
    let reassign_lines: Vec<(usize, String)> = vec![
        (1, "int x = 1;".to_owned()),
        (2, "x += 2;".to_owned()),
        (3, "if (x == 1) { assertLife(playerA, 0); }".to_owned()),
    ];
    let out_reassign = expand_bounded_for_loops(&reassign_lines, &BTreeMap::new());
    assert_eq!(out_reassign, reassign_lines);

    // M2: immutable `final int` still folds cleanly even when another variable mutates.
    let mixed_lines: Vec<(usize, String)> = vec![
        (1, "final int k = 3;".to_owned()),
        (2, "int count = 0;".to_owned()),
        (3, "count = count + 1;".to_owned()),
        (4, "if (k == 3) { assertLife(playerA, 20); }".to_owned()),
        (5, "if (count == 0) { assertLife(playerB, 0); }".to_owned()),
    ];
    let out_mixed = expand_bounded_for_loops(&mixed_lines, &BTreeMap::new());
    let rendered: Vec<&str> = out_mixed.iter().map(|(_, s)| s.trim()).collect();
    assert!(rendered.contains(&"assertLife(playerA, 20);"));
    assert!(rendered.contains(&"if (count == 0) { assertLife(playerB, 0); }"));
}
