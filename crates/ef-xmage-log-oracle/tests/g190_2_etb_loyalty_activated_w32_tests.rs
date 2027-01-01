//! Wave G190.2 integration tests for:
//! 1. General permanent ETB triggers (`draw`, `discard`, `gain life`, `search
//!    your library for a basic land` tapped/hand) scoped cleanly to ETB
//!    clauses.
//! 2. General Planeswalker loyalty abilities (`+N:`, `0:`, `-N:`) matching
//!    oracle-text lines (draw, deal damage, destroy/exile, create tokens via
//!    `spawn_tokens`, gain/lose life, add `+1/+1` counters).
//! 3. `playLand` CR 122.6 `enters with` counters.
//! 4. General `ActivateAbility` oracle-text matcher for abbreviated queries
//!    (`"{T}"`, `"{2}:"`, etc.) respecting `{T}` and CR 602.2 mana costs.
//! 5. Honest mismatches, fail-closed unmodeled abilities, and unhydrated
//!    `heliod, sun-crowned` sentinel.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, OracleHydration, execute_single_java_test,
    execute_single_java_test_with_hydration,
};

fn hydration_with(entries: &[(&str, &str)]) -> BTreeMap<String, OracleHydration> {
    let mut map = BTreeMap::new();
    for &(name, oracle) in entries {
        let _ = map.insert(
            name.to_ascii_lowercase(),
            OracleHydration {
                oracle_text: oracle.to_owned(),
                keywords: Vec::new(),
                subtypes: Vec::new(),
            },
        );
    }
    map
}

#[test]
fn permanent_etb_draw_discard_and_gain_life_execute_cleanly() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "When Grizzly Bears enters, draw two cards, target opponent discards a card, and you gain 3 life.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerA, "Plains", 2);
        addCard(Zone.HAND, playerB, "Swamp");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertHandCount(playerA, 2);
        assertHandCount(playerB, 0);
        assertGraveyardCount(playerB, "Swamp", 1);
        assertLife(playerA, 23);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave190EtbEffectsTest.java",
        "testEtbDrawDiscardGainLife",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn permanent_etb_searches_basic_land_tapped_onto_battlefield() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "When Grizzly Bears enters, search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerA, "Island");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Island", 1);
        assertTapped(playerA, "Island", true);
        assertLibraryCount(playerA, 0);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave190EtbRampTest.java",
        "testEtbBasicLandSearchTapped",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn planeswalker_loyalty_matches_oracle_lines_for_draw_tokens_and_destroy() {
    let hydration = hydration_with(&[(
        "ob nixilis reignited",
        "Starting loyalty 5. +1: Draw a card and you lose 1 life. 0: Create a 1/1 white Soldier creature token. -3: Destroy target creature.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Ob Nixilis Reignited");
        addCard(Zone.LIBRARY, playerA, "Swamp");
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "+1:");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "0:");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "-3:", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Ob Nixilis Reignited", CounterType.LOYALTY, 3);
        assertHandCount(playerA, 1);
        assertLife(playerA, 19);
        assertPermanentCount(playerA, "Soldier Token", 1);
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave190LoyaltyOracleTest.java",
        "testLoyaltyOracleLineMatching",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn play_land_applies_cr_122_6_enters_with_counters() {
    let hydration = hydration_with(&[(
        "bojuka bog",
        "This land enters tapped. Enters with 2 charge counters. {T}: Add {B}.",
    )]);
    let body = r#"
        addCard(Zone.HAND, playerA, "Bojuka Bog");
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Bojuka Bog");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Bojuka Bog", 1);
        assertTapped(playerA, "Bojuka Bog", true);
        assertCounterCount(playerA, "Bojuka Bog", CounterType.CHARGE, 2);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave190PlayLandCountersTest.java",
        "testPlayLandEntersWithCounters",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn abbreviated_activate_ability_matches_oracle_clause_and_pays_costs() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "{2}, {T}: Draw a card and you gain 2 life.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerA, "Plains");
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{2}");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, 1);
        assertLife(playerA, 22);
        assertTapped(playerA, "Grizzly Bears", true);
        assertTappedCount("Forest", true, 2);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave190AbbrevActivateTest.java",
        "testAbbreviatedActivateMatchesOracle",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn wave32_unmodeled_ability_stays_fail_closed_and_sentinel_unhydrated() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{Q}: Warp spacetime");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test(
        "Wave190FailClosedTest.java",
        "testUnmodeledAbilityStaysUnsupported",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::UnsupportedCall, "got {res:?}");

    let map = build_oracle_hydration_map(&[]);
    assert!(
        !map.contains_key("heliod, sun-crowned"),
        "sentinel card must remain unhydrated"
    );
}
