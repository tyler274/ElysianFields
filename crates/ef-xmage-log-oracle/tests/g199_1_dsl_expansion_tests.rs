//! Wave G199.1 integration tests for reusable XMage DSL lowering helpers in
//! `xmage_dsl.rs`:
//! 1. Bounded ascending `for`-loop parsing, whole-identifier substitution,
//!    single-line and multi-line expansion, nested loops, and fail-closed caps.
//! 2. Safe `Assert.assertEquals` lowering into existing `TraceAssertion`
//!    variants (plus honest skips for ambiguous/unsupported expressions).
//! 3. Common `check*` / `assertWonTheGame` helper lowering and `int` constant
//!    resolution inside `parse_xmage_java_test`.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::ir::{TraceAssertion, TraceEvent, TraceZone};
use ef_xmage_log_oracle::xmage_dsl::{
    BoundedForHeader, MAX_FOR_LOOP_ITERS, MAX_FOR_LOOP_TOTAL_EMITTED, expand_bounded_for_loops,
    lower_assert_equals_expr, parse_bounded_for_header, parse_int_const_decl,
    parse_permanent_lookup_decl, parse_xmage_java_test, subst_ident_outside_strings,
};

#[test]
fn bounded_for_header_supports_standard_forms_and_rejects_unbounded() {
    let mut ints = BTreeMap::new();
    ints.insert("LIMIT".to_owned(), 4);

    assert_eq!(
        parse_bounded_for_header("for (int i = 0; i < 6; i++) {", &ints),
        Some(BoundedForHeader {
            var: "i".to_owned(),
            start: 0,
            end: 6,
            inclusive: false,
        })
    );
    assert_eq!(
        parse_bounded_for_header("for (int k = 1; k <= LIMIT; ++k) {", &ints),
        Some(BoundedForHeader {
            var: "k".to_owned(),
            start: 1,
            end: 4,
            inclusive: true,
        })
    );
    assert_eq!(
        parse_bounded_for_header("for (int j = 0; j < 3; j += 1) {", &ints)
            .and_then(|h| h.iter_values()),
        Some(vec![0, 1, 2])
    );
    assert_eq!(
        parse_bounded_for_header("for (int j = 0; j < 2; j = j + 1) {", &ints)
            .and_then(|h| h.iter_values()),
        Some(vec![0, 1])
    );

    // Enhanced for-each, unknown bound, wrong step, and over-cap loop fail closed.
    assert!(parse_bounded_for_header("for (Card c : cards) {", &ints).is_none());
    assert!(parse_bounded_for_header("for (int i = 0; i < UNKNOWN; i++) {", &ints).is_none());
    assert!(parse_bounded_for_header("for (int i = 0; i < 5; i += 2) {", &ints).is_none());
    let huge = format!("for (int i = 0; i < {}; i++) {{", MAX_FOR_LOOP_ITERS + 1);
    assert!(
        parse_bounded_for_header(&huge, &ints)
            .and_then(|h| h.iter_values())
            .is_none()
    );
}

#[test]
fn subst_ident_preserves_strings_and_longer_identifiers() {
    let line = r#"activateAbility(i, PhaseStep.PRECOMBAT_MAIN, playerA, "i info");"#;
    let out = subst_ident_outside_strings(line, "i", "3");
    assert_eq!(
        out,
        r#"activateAbility(3, PhaseStep.PRECOMBAT_MAIN, playerA, "i info");"#
    );

    let line2 = "int info = i + item;";
    assert_eq!(
        subst_ident_outside_strings(line2, "i", "2"),
        "int info = 2 + item;"
    );
}

#[test]
fn parse_expands_single_line_and_multiline_bounded_for_loops() {
    let src = r#"
        public class Wave199ForTest extends CardTestPlayerBase {
            public void testLoops() {
                final int COUNT = 3;
                addCard(Zone.BATTLEFIELD, playerA, "Mountain", COUNT);
                for (int i = 0; i < 2; i++) { setChoice(playerA, "Mountain"); addTarget(playerA, "Mountain"); }
                for (int t = 1; t <= COUNT; ++t) {
                    attack(t, playerA, "Grizzly Bears", playerB);
                }
                for (Card c : unknownCards) {
                    skipInitShuffling();
                }
                setStopAt(3, PhaseStep.END_TURN);
                execute();
                assertLife(playerB, 20);
            }
        }
    "#;
    let trace = parse_xmage_java_test(src).expect("should parse");

    let mountains = trace
        .events
        .iter()
        .filter(|e| matches!(e, TraceEvent::PlaceCard { count: 3, .. }))
        .count();
    assert_eq!(mountains, 1);

    let choices = trace
        .events
        .iter()
        .filter(|e| matches!(e, TraceEvent::SetChoice { .. }))
        .count();
    assert_eq!(choices, 2);

    let targets = trace
        .events
        .iter()
        .filter(|e| matches!(e, TraceEvent::AddTarget { .. }))
        .count();
    assert_eq!(targets, 2);

    let attacks = trace
        .events
        .iter()
        .filter(|e| matches!(e, TraceEvent::DeclareAttacker { .. }))
        .count();
    assert_eq!(attacks, 3);
}

#[test]
fn expand_bounded_for_loops_enforces_total_emission_cap() {
    let lines = vec![
        (1, "for (int i = 0; i < 20; i++) {".to_owned()),
        (2, "for (int j = 0; j < 20; j++) {".to_owned()),
        (3, "setChoice(playerA, \"Yes\");".to_owned()),
        (4, "}".to_owned()),
        (5, "}".to_owned()),
    ];

    let expanded = expand_bounded_for_loops(&lines, &BTreeMap::new());
    assert!(
        expanded.len() <= MAX_FOR_LOOP_TOTAL_EMITTED + 16,
        "unexpected runaway expansion: {}",
        expanded.len()
    );
    // Because inner expansion exceeds MAX_FOR_LOOP_TOTAL_EMITTED, the loop is
    // preserved verbatim rather than partially truncated.
    assert!(expanded[0].1.starts_with("for (int i = 0; i < 20; i++)"));
}

#[test]
fn assert_equals_lowers_unambiguous_getters_and_skips_ambiguous() {
    let players = vec!["playerA".to_owned(), "playerB".to_owned()];
    let mut strings = BTreeMap::new();
    strings.insert("BEAR".to_owned(), "Grizzly Bears".to_owned());
    let mut ints = BTreeMap::new();
    ints.insert("EXP_LIFE".to_owned(), 17);
    let mut perms = BTreeMap::new();
    let (v, card, p) = parse_permanent_lookup_decl(
        r#"final Permanent bear = getPermanent(BEAR, playerA);"#,
        &strings,
    )
    .expect("should parse permanent lookup");
    perms.insert(v, (card, p));

    assert_eq!(
        parse_int_const_decl("final int X = -5;"),
        Some(("X".to_owned(), -5))
    );

    assert_eq!(
        lower_assert_equals_expr(
            &[
                "\"life check\"".to_owned(),
                "EXP_LIFE".to_owned(),
                "playerB.getLife()".to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::Life {
            player: "playerB".to_owned(),
            expected: 17,
        })
    );
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "2".to_owned(),
                "currentGame.getPlayer(playerA.getId()).getHand().size()".to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::HandCount {
            player: "playerA".to_owned(),
            expected: 2,
        })
    );
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "1".to_owned(),
                "playerB.getGraveyard().count(currentGame)".to_owned()
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::GraveyardCount {
            player: "playerB".to_owned(),
            expected: 1,
        })
    );
    assert_eq!(
        lower_assert_equals_expr(
            &["4".to_owned(), "playerA.getLibrary().size()".to_owned()],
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
                "1".to_owned(),
                "currentGame.getExile().getAllCards(currentGame).size()".to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::ZoneCardCount {
            player: "playerA".to_owned(),
            zone: TraceZone::Exile,
            card_name: None,
            expected: 1,
        })
    );
    assert_eq!(
        lower_assert_equals_expr(
            &[
                "3".to_owned(),
                "bear.getCounters(currentGame).getCount(CounterType.P1P1)".to_owned(),
            ],
            &players,
            &perms,
            &ints,
        ),
        Some(TraceAssertion::CounterCount {
            player: "playerA".to_owned(),
            card_name: "Grizzly Bears".to_owned(),
            counter_kind: "P1P1".to_owned(),
            expected: 3,
        })
    );

    // Ambiguous / missing-IR-variant assertions fail closed (return None).
    assert!(
        lower_assert_equals_expr(
            &["2".to_owned(), "bear.getPower().getValue()".to_owned()],
            &players,
            &perms,
            &ints,
        )
        .is_none()
    );
    assert!(
        lower_assert_equals_expr(
            &["0".to_owned(), "sim.getSavedStateSize()".to_owned()],
            &players,
            &perms,
            &ints,
        )
        .is_none()
    );
}

#[test]
fn parse_lowers_assert_equals_and_check_helpers_into_existing_ir() {
    let src = r#"
        public class Wave199HelpersTest extends CardTestPlayerBase {
            public void testHelpers() {
                addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
                Permanent bear = getPermanent("Grizzly Bears", playerA);
                checkLife("life", 1, PhaseStep.PRECOMBAT_MAIN, playerB, 18);
                checkHandCount("hand", 1, PhaseStep.PRECOMBAT_MAIN, playerA, 2);
                checkHandCardCount("bolt", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", 1);
                checkPermanentCount("bears 6", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", 1);
                checkPermanentCount("bears 7", 1, PhaseStep.PRECOMBAT_MAIN, playerB, playerA, "Grizzly Bears", 1);
                checkGraveyardCount("gy", 1, PhaseStep.PRECOMBAT_MAIN, playerB, "Shock", 1);
                checkExileCount("ex", 1, PhaseStep.PRECOMBAT_MAIN, playerB, 0);
                checkLibraryCount("lib", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Forest", 2);
                checkCommandCardCount("cmd", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sol Ring", 0);
                checkPT("pt", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", 2, 2);
                assertWonTheGame(playerA);
                Assert.assertEquals("counter check", 1, bear.getCounters(currentGame).getCount(CounterType.P1P1));
                Assert.assertEquals("unlowered", 0, sim.getSavedStateSize());
            }
        }
    "#;
    let trace = parse_xmage_java_test(src).expect("should parse");
    assert_eq!(trace.assertions.len(), 12, "got {:?}", trace.assertions);
    assert!(trace.assertions.contains(&TraceAssertion::Life {
        player: "playerB".to_owned(),
        expected: 18,
    }));
    assert!(trace.assertions.contains(&TraceAssertion::PowerToughness {
        player: "playerA".to_owned(),
        card_name: "Grizzly Bears".to_owned(),
        power: 2,
        toughness: 2,
    }));
    assert!(trace.assertions.contains(&TraceAssertion::Winner {
        player: "playerA".to_owned(),
    }));
    assert!(trace.assertions.contains(&TraceAssertion::CounterCount {
        player: "playerA".to_owned(),
        card_name: "Grizzly Bears".to_owned(),
        counter_kind: "P1P1".to_owned(),
        expected: 1,
    }));
    assert!(
        trace
            .notes
            .iter()
            .any(|n| n.contains("unlowered `Assert.assertEquals`")),
        "expected honest note for unlowered assertEquals, got {:?}",
        trace.notes
    );
}
