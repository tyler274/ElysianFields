//! Wave G202.1 integration tests for general CR fixes:
//! 1. CR 508.1d opponent forced-attack requirement ("must attack you ... each
//!    combat if able").
//! 2. CR 702.7b / 702.2b AI blocker avoids futile trade into First Strike +
//!    Deathtouch.
//! 3. CR 707.2 / 400.7 activated copy-from-graveyard ability exiles the card
//!    and copies its name, stats, and keywords.
//! 4. CR 601.2d AI fallback distributes `+1/+1` counters when no
//!    `addTargetAmount` is scripted.
//! 5. CR 701.10 counter doubling skips `-1/-1` counters on own permanents for
//!    "any number of target permanents".

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, OracleHydration, execute_single_java_test,
    execute_single_java_test_with_hydration,
};

fn hydration_with(entries: &[(&str, &str, &[&str])]) -> BTreeMap<String, OracleHydration> {
    let mut map = BTreeMap::new();
    for &(name, oracle, subtypes) in entries {
        let _ = map.insert(
            name.to_ascii_lowercase(),
            OracleHydration {
                oracle_text: oracle.to_owned(),
                keywords: Vec::new(),
                subtypes: subtypes.iter().map(|s| (*s).to_owned()).collect(),
            },
        );
    }
    map
}

#[test]
fn opponent_forced_attack_requirement_forces_small_creature_to_attack() {
    let hydration = hydration_with(&[(
        "Trove of Temptation",
        "Each opponent must attack you or a planeswalker you control with at least one creature each combat if able.",
        &[],
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Trove of Temptation", 1);
        skipInitShuffling();
        block(1, playerB, "Hill Giant", "Grizzly Bears");
        checkAttackers("forced attack", 1, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertGraveyardCount(playerA, "Grizzly Bears", 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave202ForcedAttackTest.java",
        "testOpponentForcedAttack",
        "CardTestPlayerBaseAI",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn ai_blocker_does_not_suicide_into_first_strike_deathtouch() {
    let hydration = hydration_with(&[
        ("Grizzly Bears", "First strike, deathtouch.", &["BEAR"]),
        ("Hill Giant", "", &["GIANT"]),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Hill Giant", 1);
        skipInitShuffling();
        attack(1, playerA, "Grizzly Bears");
        checkBlockers("no suicide vs fs dt", 1, playerB, "");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave202BlockerFsDtTest.java",
        "testBlockerSkipsFirstStrikeDeathtouch",
        "CardTestPlayerBaseAI",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn activated_copy_from_graveyard_exiles_and_copies_name_and_stats() {
    let hydration = hydration_with(&[(
        "Dimir Doppelganger",
        "{1}{U}{B}: Exile target creature card from a graveyard. Dimir Doppelganger becomes a copy of that card, except it has this ability.",
        &["SHAPESHIFTER"],
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Dimir Doppelganger", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Swamp", 1);
        addCard(Zone.GRAVEYARD, playerB, "Hill Giant", 1);
        skipInitShuffling();
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{1}{U}{B}: Exile target");
        addTarget(playerA, "Hill Giant");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Hill Giant", 1);
        assertExileCount("Hill Giant", 1);
        assertPowerToughness(playerA, "Hill Giant", 3, 3);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave202CopyFromGyTest.java",
        "testCopyFromGraveyard",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn distribute_counters_ai_fallback_places_counters_on_controller_creature() {
    let hydration = hydration_with(&[(
        "Blessings of Nature",
        "Distribute four +1/+1 counters among any number of target creatures.",
        &[],
    )]);
    let body = r#"
        addCard(Zone.HAND, playerA, "Blessings of Nature", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 5);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Blessings of Nature");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPowerToughness(playerA, "Grizzly Bears", 6, 6);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave202DistributeAiTest.java",
        "testDistributeAiFallback",
        "CardTestPlayerBaseAI",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn double_counters_any_number_skips_minus_one_counters_on_own_permanents() {
    let hydration = hydration_with(&[
        (
            "Deepglow Skate",
            "When Deepglow Skate enters, double the number of each kind of counter on any number of target permanents.",
            &["FISH"],
        ),
        (
            "Chainbreaker",
            "Chainbreaker enters with two -1/-1 counters on it.",
            &["SCARECROW"],
        ),
    ]);
    let body = r#"
        addCard(Zone.HAND, playerA, "Deepglow Skate", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Island", 5);
        addCard(Zone.BATTLEFIELD, playerA, "Chainbreaker", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCounters(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears", CounterType.P1P1, 2);
        skipInitShuffling();
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Deepglow Skate");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertCounterCount(playerA, "Grizzly Bears", CounterType.P1P1, 4);
        assertCounterCount(playerA, "Chainbreaker", CounterType.M1M1, 2);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave202DoublePositiveTest.java",
        "testDoubleAnyNumberSkipsMinus",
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
        "Wave202MismatchTest.java",
        "testWrongLifeMismatches",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::EngineMismatch, "got {res:?}");
    let empty = build_oracle_hydration_map(&[]);
    assert!(!empty.contains_key("heliod, sun-crowned"));
}
