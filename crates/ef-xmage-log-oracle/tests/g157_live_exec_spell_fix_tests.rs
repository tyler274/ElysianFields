#![forbid(unsafe_code)]

use ef_xmage_log_oracle::live_batch_executor::{LiveExecBucket, execute_single_java_test};

#[test]
fn parses_multiline_check_playable_ability_and_parenthesized_int_expressions() {
    let body = r#"
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        checkPlayableAbility(
            "can cast bears across lines",
            1,
            PhaseStep.PRECOMBAT_MAIN,
            playerA,
            "Cast Grizzly Bears",
            true
        );
        setLife(playerB, 20 - ((15 - 1) * 2));
        assertLife(playerB, -8);
        assertLife(playerA, (10 + 10) / 1);
    "#;
    let res = execute_single_java_test(
        "g157_expr.java",
        "G157::multiline_and_parens",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 3);
}

#[test]
fn supports_assert_type_with_subtype_and_eval_int_in_zone_and_counter_asserts() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp");
        addCard(Zone.BATTLEFIELD, playerA, "Serra Angel");
        addCounters(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Serra Angel", CounterType.P1P1, 8);
        assertType("Swamp", CardType.LAND, SubType.SWAMP);
        assertType(playerA, "Serra Angel", CardType.CREATURE, SubType.ANGEL);
        assertCounterCount(playerA, "Serra Angel", CounterType.P1P1, 4 * 2);
        assertPermanentCount(playerA, "Serra Angel", 2 - 1);
        assertCounterCount(playerA, CounterType.POISON, 0);
    "#;
    let res = execute_single_java_test(
        "g157_types.java",
        "G157::type_subtype_and_counters",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "{res:?}");
    assert_eq!(res.assertions_checked, 7);

    // Negative check: wrong subtype reports honest mismatch.
    let neg_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Serra Angel");
        assertType(playerA, "Serra Angel", CardType.CREATURE, SubType.BEAR);
    "#;
    let neg_res = execute_single_java_test(
        "g157_types.java",
        "G157::type_subtype_mismatch",
        "CardTestPlayerBase",
        neg_body,
    );
    assert_eq!(
        neg_res.bucket,
        LiveExecBucket::EngineMismatch,
        "{neg_res:?}"
    );
    let mm = neg_res.mismatch.expect("mismatch expected");
    assert_eq!(mm.kind, "assertSubtype");
    assert_eq!(mm.expected, "true");
    assert_eq!(mm.actual, "false");
}

#[test]
fn unmodeled_player_counter_rejects_honestly_and_untagged_zone_count_matches_tagged_cards() {
    let energy_body = r#"
        assertCounterCount(playerA, CounterType.ENERGY, 1);
    "#;
    let energy_res = execute_single_java_test(
        "g157_energy.java",
        "G157::energy_honest_reject",
        "CardTestPlayerBase",
        energy_body,
    );
    assert_eq!(
        energy_res.bucket,
        LiveExecBucket::UnsupportedCall,
        "{energy_res:?}"
    );
    assert_eq!(energy_res.primary_reason, "unmodeled_player_counter:ENERGY");

    let tag_body = r#"
        String lionTag = "Silvercoat Lion@one";
        addCard(Zone.HAND, playerA, lionTag);
        addCard(Zone.HAND, playerA, "Silvercoat Lion@two");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears@def");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", "Grizzly Bears@def");
        assertHandCount(playerA, "Silvercoat Lion", 2);
        assertHandCount(playerA, "Silvercoat Lion@one", 1);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
    "#;
    let tag_res = execute_single_java_test(
        "g157_tags.java",
        "G157::tagged_zone_counts",
        "CardTestPlayerBase",
        tag_body,
    );
    assert_eq!(tag_res.bucket, LiveExecBucket::Pass, "{tag_res:?}");
    assert_eq!(tag_res.assertions_checked, 4);
}
