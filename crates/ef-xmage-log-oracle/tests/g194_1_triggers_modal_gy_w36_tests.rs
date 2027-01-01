//! Wave G194.1 integration tests for:
//! 1. CR 700.2 modal spell resolution (`Choose one` + `setModeChoice` lookahead
//!    and `"lose life equal to its toughness"`).
//! 2. CR 503.1 upkeep triggers (`at the beginning of your/each upkeep`).
//! 3. Creature ETB watcher triggers (`whenever a/another creature enters`).
//! 4. Self and watcher dies triggers (`when this creature dies`, `whenever a
//!    creature dies`).
//! 5. CR 702.138 Escape casting from graveyard (`using escape`) and
//!    `checkPlayableAbility` graveyard escape visibility.
//! 6. Honest mismatch and unhydrated `heliod, sun-crowned` sentinel.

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
fn modal_spell_respects_set_mode_choice_and_toughness_life_loss() {
    let hydration = hydration_with(&[(
        "murder",
        "Choose one - Return target creature to its owner's hand; Destroy target creature and you lose life equal to its toughness; You gain 5 life.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 3);
        addCard(Zone.BATTLEFIELD, playerB, "Grizzly Bears");
        addCard(Zone.HAND, playerA, "Murder");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Murder", "Grizzly Bears");
        setModeChoice(playerA, "2");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerB, "Grizzly Bears", 0);
        assertGraveyardCount(playerB, "Grizzly Bears", 1);
        assertLife(playerA, 18);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave194ModalTest.java",
        "testModalDestroyAndLoseLife",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn upkeep_triggers_fire_on_turn_advance() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "At the beginning of your upkeep, draw a card and you gain 2 life.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerA, "Forest", 2);
        skipInitShuffling();
        setStopAt(3, PhaseStep.END_TURN);
        execute();
        assertHandCount(playerA, 1);
        assertLife(playerA, 22);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave194UpkeepTest.java",
        "testYourUpkeepTrigger",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn creature_etb_watcher_triggers_gain_life_and_ping_each_opponent() {
    let hydration = hydration_with(&[
        (
            "silvercoat lion",
            "Whenever another creature you control enters, you gain 1 life and it deals 1 damage to each opponent.",
        ),
        ("grizzly bears", ""),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerA, 21);
        assertLife(playerB, 19);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave194EtbWatcherTest.java",
        "testEtbWatcherGainAndPing",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn dies_triggers_fire_self_and_surviving_watcher() {
    let hydration = hydration_with(&[
        ("grizzly bears", "When this creature dies, draw a card."),
        (
            "silvercoat lion",
            "Whenever another creature dies, each opponent loses 1 life.",
        ),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 3);
        addCard(Zone.BATTLEFIELD, playerA, "Silvercoat Lion");
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears");
        addCard(Zone.LIBRARY, playerA, "Forest");
        addCard(Zone.HAND, playerA, "Murder");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Murder", "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Grizzly Bears", 1);
        assertHandCount(playerA, 1);
        assertLife(playerB, 19);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave194DiesTest.java",
        "testDiesSelfAndWatcher",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn escape_cast_exiles_fodder_and_resolves_onto_battlefield() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "Escape-{1}{G}, Exile two other cards from your graveyard.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.GRAVEYARD, playerA, "Grizzly Bears");
        addCard(Zone.GRAVEYARD, playerA, "Plains", 2);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears using Escape");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertGraveyardCount(playerA, 0);
        assertExileCount(playerA, 2);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave194EscapeTest.java",
        "testEscapeCastFromGraveyard",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn check_playable_ability_sees_escape_card_in_graveyard() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "Escape-{1}{G}, Exile two other cards from your graveyard.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 2);
        addCard(Zone.GRAVEYARD, playerA, "Grizzly Bears");
        skipInitShuffling();
        checkPlayableAbility("escape playable", 1, PhaseStep.PRECOMBAT_MAIN, playerA, "Cast Grizzly Bears", true);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave194EscapePlayableTest.java",
        "testCheckPlayableEscape",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn honest_mismatch_and_unhydrated_heliod_sentinel() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertLife(playerB, 19);
    "#;
    let res = execute_single_java_test(
        "Wave194MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
